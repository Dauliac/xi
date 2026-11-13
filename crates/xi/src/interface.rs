use std::{io, path::PathBuf};

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_verbosity_flag::InfoLevel;
use xi_core::{
  args::{HasBuildArgs, HasCacheArgs, HasInstallableArgs},
  checks::{FeatureRequirements, NoFeatures},
  command::ElevationStrategy,
};
use xi_nixos;

use crate::{
  Result,
  config::{BuildConfig, CacheConfig},
};

#[derive(Parser, Debug)]
#[command(
    version = crate::long_version(),
    about,
    long_about = None,
    styles=xi_core::cli_help::styles(),
    propagate_version = false,
    help_template = "
{name} {version}
{about-with-newline}
{usage-heading} {usage}

{all-args}{after-help}
"
)]
/// Yet another nix helper
pub struct Main {
  #[command(flatten)]
  /// Increase logging verbosity, can be passed multiple times for
  /// more detailed logs.
  pub verbosity: clap_verbosity_flag::Verbosity<InfoLevel>,

  #[arg(
    short,
    long,
    global = true,
    env = "XI_ELEVATION_STRATEGY",
    value_hint = clap::ValueHint::CommandName,
    alias = "elevation-program"
  )]
  /// Choose the privilege elevation strategy.
  ///
  /// Can be a path to an elevation program (e.g., /usr/bin/sudo),
  /// or one of: 'none' (no elevation),
  /// 'passwordless' (use elevation without password prompt for remote hosts
  /// with NOPASSWD configured), or 'auto' (automatically detect available
  /// elevation programs in order: doas, sudo, run0, pkexec)
  pub elevation_strategy: Option<xi_core::command::ElevationStrategyArg>,

  #[arg(
    long,
    global = true,
    env = "XI_CONFIG",
    value_hint = clap::ValueHint::FilePath
  )]
  /// Path to the general settings config.toml, highest-precedence
  /// rung of the config cascade (system `/etc/xi/config.toml` <
  /// user `$XDG_CONFIG_HOME/xi/config.toml` < project
  /// `.xi.toml`/`.xi.local.toml` < this).
  pub config: Option<PathBuf>,

  #[command(subcommand)]
  pub command: XiCommand,
}

#[derive(Subcommand, Debug)]
#[command(disable_help_subcommand = true)]
pub enum XiCommand {
  // -- Per-scope ops --
  // These four no longer own activation - `xi deploy` does. What is left
  // here is per-scope work `deploy` deliberately does not cover: build
  // without activating, the non-switch NixOS activation verbs, the Nix
  // REPL, generation listing and rollback, VM and disk images, sources
  // and deployment-status inspection, and the system-manager bootstrap
  // reversal. Hence the "Per-scope ops" heading rather than the former
  // "Config mgmt": managing the configuration is `deploy`'s job now.
  //
  // `nixos` is the spelling the xi-sources-model scope table uses;
  // `os` stays the primary name.
  #[command(alias = "nixos")]
  Os(xi_nixos::args::OsArgs),
  Home(xi_home::args::HomeArgs),
  Darwin(xi_darwin::args::DarwinArgs),
  System(crate::system::args::SystemArgs),
  /// Rejected on purpose: points at the `xi deploy` invocations that
  /// replaced the four removed `xi <scope> switch` verbs.
  #[command(hide = true)]
  Switch,

  // -- Flake ops --
  Build(xi_flake::args::BuildArgs),
  Check(xi_flake::args::CheckArgs),
  Run(xi_flake::args::RunArgs),
  Fmt(xi_flake::args::FmtArgs),
  #[command(name = "show")]
  FlakeShow(xi_flake::args::ShowArgs),
  Init(xi_flake::args::InitArgs),
  Update(xi_flake::args::UpdateArgs),
  Ci(xi_flake::args::CiArgs),
  Lib(xi_flake::args::LibArgs),
  Test(xi_flake::args::TestArgs),
  Doctor(xi_flake::args::DoctorArgs),

  // -- Deployment --
  // `deploy-legacy` and `push`, deprecated alongside the four `<scope>
  // switch` verbs, are gone from the CLI entirely; `push`'s
  // orchestration logic itself stays, since `xi deploy`'s fleet-rollout
  // decision dispatches straight into
  // `xi_deploy::push::orchestrate::run` without going through this
  // enum. The worked examples `--help` prints live on
  // `DeployArgs`'s own `after_long_help`, not here: this doc comment is
  // also what the one-line command listing in `xi --help` shows, so it
  // has to stay short.
  /// Build and activate a configuration, here or across a fleet
  ///
  /// The one verb for every activation: this host or a remote one, the
  /// system half or the user half, one machine or the whole fleet. With
  /// no flags it resolves what to do from host state - which scopes have
  /// adopted sources, whether this host is itself a fleet member,
  /// whether the source tree is dirty, whether an inventory or any flake
  /// deploy outputs exist at all - and every one of those decisions has
  /// a flag that forces it (`--local`, `--fleet`, `--scope`,
  /// `--mechanism`, `--target`).
  ///
  /// `xi deploy --help` lists worked examples; `xi deploy -n` prints the
  /// plan it resolved without building or activating anything.
  Deploy(xi_deploy::unified_args::DeployArgs),

  // -- Development --
  Develop(xi_develop::args::DevelopArgs),
  Search(xi_search::args::SearchArgs),
  Repl(xi_repl::args::ReplArgs),
  Vm(xi_vm::args::VmArgs),

  // -- Agentic --
  Agent(xi_agent::args::AgentArgs),
  Auth(xi_auth::args::AuthArgs),

  // -- Other --
  Cache(crate::cache::args::CacheProxy),
  Clean(crate::clean::args::CleanProxy),
  Nix(crate::proxy::NixProxyArgs),
  /// Generate shell completions for xi
  Completions(CompletionsArgs),
}

/// Bounded-context groups for the top-level command list, in display order.
///
/// clap has no native concept of subcommand groups (only a single
/// app-wide `subcommand_help_heading`), so [`grouped_help`] delegates to
/// [`xi_core::cli_help::grouped_help`], which renders clap's own help
/// text and splices these headings into the `Commands:` section by
/// matching each line's command name against this table. Keep it in
/// sync with the `// -- Group --` comments on [`XiCommand`] above  - those
/// comments are what a human reads when adding a command; this table is
/// what the renderer reads.
const COMMAND_GROUPS: &[(&str, &[&str])] = &[
  ("Per-scope ops", &["os", "home", "darwin", "system"]),
  ("Flake ops", &[
    "build", "check", "run", "fmt", "show", "init", "update", "ci", "lib",
    "test", "doctor",
  ]),
  ("Deployment", &["deploy", "deploy-legacy", "push"]),
  ("Development", &["develop", "search", "repl", "vm"]),
  ("Agentic", &["agent", "auth"]),
  ("Other", &["cache", "clean", "nix", "completions"]),
];

/// Render the top-level `xi` help with its `Commands:` section grouped by
/// bounded context, instead of the flat alphabetical-by-declaration list
/// clap renders by default.
///
/// Delegates all formatting (column alignment, wrapping, color styling)
/// to [`xi_core::cli_help::grouped_help`], which renders clap's own long
/// help and only splices group headings into the `Commands:` block, so
/// this stays correct as commands are added, renamed, or re-described
/// without any hand-maintained duplicate text, and stays in sync with
/// clap's own `--help` styling.
#[must_use]
pub fn grouped_help() -> String {
  let mut cmd = <Main as CommandFactory>::command();
  xi_core::cli_help::grouped_help(&mut cmd, COMMAND_GROUPS)
}

#[derive(Parser, Debug)]
pub struct CompletionsArgs {
  /// Shell to generate completions for
  #[arg(value_enum)]
  pub shell: CompletionShell,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum CompletionShell {
  Bash,
  Elvish,
  Fish,
  #[value(name = "powershell")]
  PowerShell,
  Zsh,
  Nushell,
}

/// The single place that knows which `XiCommand` variants embed a
/// [`xi_core::args::CacheArgs`] - every config-defaults/pull-flags
/// function that wants to read or set it calls [`Self::cache_args_mut`]
/// instead of re-deriving its own match, so adding a new
/// cache-capable command (or forgetting to wire an existing one in)
/// is a one-line change here rather than an easy-to-miss edit in
/// every caller.
impl HasCacheArgs for XiCommand {
  fn cache_args_mut(&mut self) -> Option<&mut xi_core::args::CacheArgs> {
    match self {
      Self::Os(args) => args.cache_args_mut(),
      Self::Home(args) => args.cache_args_mut(),
      Self::Darwin(args) => args.cache_args_mut(),
      Self::System(args) => args.cache_args_mut(),
      Self::Build(args) => args.cache_args_mut(),
      Self::Deploy(args) => args.cache_args_mut(),
      Self::Vm(args) => args.cache_args_mut(),
      Self::Develop(args) => args.cache_args_mut(),
      _ => None,
    }
  }
}

impl XiCommand {
  /// The sources scope this command deploys, if it is a scope verb that
  /// actually needs `nix` on `PATH`.
  ///
  /// The four config-management verbs have a fixed scope; `push` is a
  /// fifth, with a per-invocation scope from its own `--scope` flag
  /// (`push` has no parent verb to inherit one from). Everything else
  /// (`build`, `search`, `agent`, ...) is scope-less and skips the
  /// installer pre-check entirely.
  ///
  /// Each verb's `Sources`/`Status` subcommand only reads config and the
  /// state dir - it never evaluates a flake - so it is exempted here too,
  /// the same way `get_feature_requirements` exempts it from needing a
  /// real flake context despite sharing `FlakeFeatures`' classification.
  /// Without this, `sudo xi system status` fails on "nix is not on PATH"
  /// before it ever gets to read anything, because `sudo` resets `PATH`
  /// and drops the invoking user's `nix`.
  #[must_use]
  pub const fn sources_scope(&self) -> Option<xi_core::sources::Scope> {
    match self {
      Self::Os(args) => {
        match &args.subcommand {
          xi_nixos::args::OsSubcommand::Sources(_) => None,
          _ => Some(xi_nixos::args::OsArgs::scope()),
        }
      },
      Self::Home(args) => {
        match &args.subcommand {
          xi_home::args::HomeSubcommand::Sources(_)
          | xi_home::args::HomeSubcommand::Status(_) => None,
          _ => Some(xi_home::args::HomeArgs::scope()),
        }
      },
      Self::Darwin(args) => {
        match &args.subcommand {
          xi_darwin::args::DarwinSubcommand::Sources(_) => None,
          _ => Some(xi_darwin::args::DarwinArgs::scope()),
        }
      },
      Self::System(args) => {
        match &args.subcommand {
          crate::system::args::SystemSubcommand::Sources(_)
          | crate::system::args::SystemSubcommand::Status(_) => None,
          _ => Some(crate::system::args::SystemArgs::scope()),
        }
      },
      Self::Deploy(args) => {
        Some(match args.scope {
          Some(xi_deploy::unified_args::DeployScope::User) => {
            xi_core::sources::Scope::User
          },
          _ => xi_core::sources::Scope::System,
        })
      },
      _ => None,
    }
  }

  /// Whether this invocation needs `nix` on `PATH` at all.
  ///
  /// `false` for exactly the `Sources`/`Status` subcommands [`sources_scope`]
  /// already exempts from the installer pre-check - they only read config
  /// and the state dir - plus `Completions`, which short-circuits before
  /// any check runs. Everything else, scope verb or not, still needs `nix`
  /// (a scope-less command like `build` has no [`sources_scope`] either,
  /// but unlike `status` it genuinely evaluates a flake).
  ///
  /// [`sources_scope`]: Self::sources_scope
  #[must_use]
  pub const fn needs_nix(&self) -> bool {
    match self {
      Self::Os(args) => {
        !matches!(args.subcommand, xi_nixos::args::OsSubcommand::Sources(_))
      },
      Self::Home(args) => {
        !matches!(
          args.subcommand,
          xi_home::args::HomeSubcommand::Sources(_)
            | xi_home::args::HomeSubcommand::Status(_)
        )
      },
      Self::Darwin(args) => {
        !matches!(
          args.subcommand,
          xi_darwin::args::DarwinSubcommand::Sources(_)
        )
      },
      Self::System(args) => {
        !matches!(
          args.subcommand,
          crate::system::args::SystemSubcommand::Sources(_)
            | crate::system::args::SystemSubcommand::Status(_)
        )
      },
      Self::Completions(..) => false,
      _ => true,
    }
  }

  #[must_use]
  pub fn get_feature_requirements(&self) -> Box<dyn FeatureRequirements> {
    match self {
      Self::Os(args) => args.get_feature_requirements(),
      Self::Home(args) => args.get_feature_requirements(),
      Self::Darwin(args) => args.get_feature_requirements(),
      Self::System(args) => args.get_feature_requirements(),
      Self::Build(..)
      | Self::Check(..)
      | Self::Run(..)
      | Self::Fmt(..)
      | Self::FlakeShow(..)
      | Self::Develop(..)
      | Self::Init(..)
      | Self::Update(..)
      | Self::Ci(..)
      | Self::Lib(..)
      | Self::Test(..)
      | Self::Doctor(..)
      | Self::Deploy(..)
      | Self::Repl(..) => Box::new(xi_core::checks::FlakeFeatures),
      Self::Vm(args) => args.get_feature_requirements(),
      Self::Agent(..)
      | Self::Switch
      | Self::Search(..)
      | Self::Auth(..)
      | Self::Cache(..)
      | Self::Clean(..)
      | Self::Nix(..)
      | Self::Completions(..) => Box::new(NoFeatures),
    }
  }

  /// Apply cache defaults from config.toml to all commands that have
  /// cache args. Config values are lowest priority (CLI > env > config).
  ///
  /// Dispatch itself lives in [`HasCacheArgs for XiCommand`]: every
  /// command variant with a [`xi_core::args::CacheArgs`] field wires
  /// in there, once, instead of in every function that wants to read
  /// or set it - a new variant (or a `--push-to`-capable command that
  /// forgets to add itself to a hand-rolled match here) used to mean
  /// `xi deploy` silently never pushed or pulled from any configured
  /// cache at all, see xi-fxgx's own regression.
  pub fn apply_cache_config(&mut self, cache_config: &CacheConfig) {
    if let Some(cache) = self.cache_args_mut() {
      cache.apply_config_defaults(
        &cache_config.targets,
        cache_config.async_push,
        cache_config.max_parallel_jobs,
      );
    }
  }

  /// Apply build defaults from config.toml to all commands that have
  /// build-related args. Config values are lowest priority (CLI > env >
  /// config).
  pub fn apply_build_config(&mut self, build_config: &BuildConfig) {
    let no_nom = !build_config.nom;
    let show_trace = build_config.show_trace;
    let keep_going = build_config.keep_going;
    let impure = build_config.impure;
    let accept_flake_config = build_config.accept_flake_config;
    let offline = build_config.offline;
    let max_jobs = build_config.max_jobs;
    let connect_timeout = build_config.connect_timeout;

    // Helper: apply passthrough defaults to NixPassthroughArgs (xi-flake)
    let apply_flake = |passthrough: &mut xi_flake::args::NixPassthroughArgs| {
      passthrough.apply_build_defaults(
        show_trace,
        keep_going,
        impure,
        accept_flake_config,
        offline,
        max_jobs,
        connect_timeout,
      );
    };

    // Helper: apply no_nom default (only if not already set by flag/env)
    let apply_nom = |no_nom_field: &mut bool| {
      if !*no_nom_field {
        *no_nom_field = no_nom;
      }
    };

    // Helper: apply ci_backend default (only if CLI is Auto = not overridden)
    let apply_ci_backend = |backend_field: &mut xi_flake::args::CiBackend| {
      if matches!(backend_field, xi_flake::args::CiBackend::Auto) {
        *backend_field = match build_config.ci_backend.as_str() {
          "devour-flake" => xi_flake::args::CiBackend::DevourFlake,
          "nix-fast-build" => xi_flake::args::CiBackend::NixFastBuild,
          _ => xi_flake::args::CiBackend::Auto,
        };
      }
    };

    // Config-management commands: use HasBuildArgs trait for passthrough
    {
      let passthrough = match self {
        Self::Os(args) => args.build_passthrough_mut(),
        Self::Home(args) => args.build_passthrough_mut(),
        Self::Darwin(args) => args.build_passthrough_mut(),
        Self::System(args) => args.build_passthrough_mut(),
        Self::Develop(args) => Some(&mut args.passthrough),
        _ => None,
      };
      if let Some(pt) = passthrough {
        pt.apply_build_defaults(
          show_trace,
          keep_going,
          impure,
          accept_flake_config,
          offline,
          max_jobs,
          connect_timeout,
        );
      }
    }

    // Config-management commands: use HasBuildArgs trait for no_nom
    {
      let no_nom_field = match self {
        Self::Os(args) => args.no_nom_mut(),
        Self::Home(args) => args.no_nom_mut(),
        Self::Darwin(args) => args.no_nom_mut(),
        Self::System(args) => args.no_nom_mut(),
        Self::Develop(args) => Some(&mut args.no_nom),
        _ => None,
      };
      if let Some(field) = no_nom_field {
        apply_nom(field);
      }
    }

    // Flake commands: use xi-flake's NixPassthroughArgs directly
    match self {
      Self::Build(args) => {
        apply_nom(&mut args.no_nom);
        apply_ci_backend(&mut args.backend);
        apply_flake(&mut args.passthrough);
      },
      Self::Check(args) => {
        apply_nom(&mut args.no_nom);
        apply_flake(&mut args.passthrough);
      },
      Self::Run(args) => {
        apply_nom(&mut args.no_nom);
        apply_flake(&mut args.passthrough);
      },
      Self::Fmt(args) => {
        apply_nom(&mut args.no_nom);
        apply_flake(&mut args.passthrough);
      },
      Self::Ci(args) => {
        apply_nom(&mut args.no_nom);
        apply_ci_backend(&mut args.backend);
        apply_flake(&mut args.passthrough);
      },
      Self::Test(args) => {
        apply_nom(&mut args.no_nom);
        apply_flake(&mut args.passthrough);
      },
      _ => {},
    }
  }

  /// The nix command kind this xi command ends up invoking, plus the
  /// `nix flake <sub>` subcommand when there is one.
  ///
  /// The subcommand matters because `CommandKind::Flake` is too coarse to
  /// gate on: its single variant covers `update`, `lock`, `check`, `show`
  /// and `metadata` alike.
  const fn nix_command_shape(
    &self,
  ) -> Option<(nix_command::CommandKind, Option<&'static str>)> {
    use nix_command::CommandKind as K;

    match self {
      // The activation verbs sit in the same arm as `xi build` because
      // they all end in a `nix build`  -  of a configuration's toplevel
      // rather than of a flake output, which the flag does not care
      // about. Leaving them out is what made a `.xi.local.toml` pointing
      // an input at a local checkout inert for the one set of commands
      // that actually installs the result, with no report to say so.
      // Their read-only subcommands (`sources`, `status`, `repl`,
      // `info`, `rollback`) are filtered out by
      // [`Self::activation_passthrough_mut`], the single place that
      // knows which subcommands carry a build passthrough.
      Self::Build(_)
      | Self::Ci(_)
      | Self::Test(_)
      | Self::Os(_)
      | Self::Home(_)
      | Self::Darwin(_)
      | Self::System(_)
      | Self::Deploy(_) => Some((K::Build, None)),
      Self::Check(_) => Some((K::Flake, Some("check"))),
      Self::Run(_) => Some((K::Run, None)),
      Self::Fmt(_) => Some((K::Fmt, None)),
      Self::Develop(_) => Some((K::Develop, None)),
      Self::FlakeShow(_) => Some((K::Flake, Some("show"))),
      // Lock-writing: must never receive the flag.
      Self::Update(_) => Some((K::Flake, Some("update"))),
      _ => None,
    }
  }

  /// Whether this command is an activation verb, whose subcommand - not
  /// the verb - decides whether a build happens at all.
  const fn is_activation_verb(&self) -> bool {
    matches!(
      self,
      Self::Os(_)
        | Self::Home(_)
        | Self::Darwin(_)
        | Self::System(_)
        | Self::Deploy(_)
    )
  }

  /// The build passthrough an activation verb installs the resolved
  /// cascade onto.
  ///
  /// `None` for a verb's read-only subcommands (`sources`, `status`,
  /// `repl`, `info`, `rollback`), which never invoke a build. That
  /// doubles as the gate that keeps the per-invocation report off a
  /// command which would not apply anything: reporting an override there
  /// would advertise a substitution that never happened.
  fn activation_passthrough_mut(
    &mut self,
  ) -> Option<&mut xi_core::args::NixBuildPassthroughArgs> {
    match self {
      Self::Os(args) => args.build_passthrough_mut(),
      Self::Home(args) => args.build_passthrough_mut(),
      Self::Darwin(args) => args.build_passthrough_mut(),
      Self::System(args) => args.build_passthrough_mut(),
      Self::Deploy(args) => Some(&mut args.passthrough),
      _ => None,
    }
  }

  /// Resolve `build.override_input` through the whole cascade and install
  /// the result on whichever passthrough args this command carries.
  ///
  /// Config is the lowest priority: a `--override-input` flag still wins
  /// per input name, resolved at emission time.
  pub fn apply_override_input_config(
    &mut self,
    build_config: &crate::config::BuildConfig,
  ) {
    use xi_core::override_input as oi;

    let Some((kind, flake_sub)) = self.nix_command_shape() else {
      return;
    };

    // An activation verb's read-only subcommands carry no build
    // passthrough, so there is nothing to install and nothing honest to
    // report for them.
    if self.is_activation_verb() && self.activation_passthrough_mut().is_none()
    {
      return;
    }

    let cwd = xi_core::util::original_or_current_dir();
    let flake_dir = oi::discover_flake_dir(&cwd);

    // `.xi.toml` and `.xi.local.toml` live next to `flake.nix`.
    let project = flake_dir
      .as_deref()
      .map_or_else(Vec::new, |dir| xi_flake::project_override_input(Some(dir)));

    let env_raw = std::env::var("XI_OVERRIDE_INPUT").ok();

    // The CLI pairs already on the struct, so a flag can replace a
    // configured entry by name rather than being concatenated after it.
    let cli_pairs = self.override_input_pairs().unwrap_or_default();

    let ctx = oi::ResolveContext {
      global: &build_config.override_input,
      project: &project,
      env_raw: env_raw.as_deref(),
      cli_pairs: &cli_pairs,
      flake_dir: flake_dir.as_deref(),
      cwd: &cwd,
      kind,
      flake_subcommand: flake_sub,
    };

    let outcome = match oi::resolve_for_command(&ctx) {
      Ok(outcome) => outcome,
      Err(e) => {
        // Loud, not silently skipped: a misconfigured override changes
        // what gets built.
        tracing::error!("{e}");
        return;
      },
    };

    oi::report(&outcome);

    let resolved: std::collections::BTreeMap<String, String> = outcome
      .resolved
      .iter()
      .map(|r| (r.name.clone(), r.flakeref.clone()))
      .collect();

    if resolved.is_empty() {
      return;
    }

    self.install_override_input(&resolved);
  }

  /// The `--override-input` pairs already parsed from the command line.
  fn override_input_pairs(&mut self) -> Option<Vec<String>> {
    if let Some(pt) = self.activation_passthrough_mut() {
      return Some(pt.override_input.clone());
    }

    match self {
      Self::Build(args) => Some(args.passthrough.override_input.clone()),
      Self::Check(args) => Some(args.passthrough.override_input.clone()),
      Self::Run(args) => Some(args.passthrough.override_input.clone()),
      Self::Fmt(args) => Some(args.passthrough.override_input.clone()),
      Self::Ci(args) => Some(args.passthrough.override_input.clone()),
      Self::Test(args) => Some(args.passthrough.override_input.clone()),
      Self::Develop(args) => Some(args.passthrough.override_input.clone()),
      _ => None,
    }
  }

  fn install_override_input(
    &mut self,
    resolved: &std::collections::BTreeMap<String, String>,
  ) {
    if let Some(pt) = self.activation_passthrough_mut() {
      pt.apply_override_input_defaults(resolved);
      return;
    }

    match self {
      Self::Build(args) => {
        args.passthrough.apply_override_input_defaults(resolved);
      },
      Self::Check(args) => {
        args.passthrough.apply_override_input_defaults(resolved);
      },
      Self::Run(args) => {
        args.passthrough.apply_override_input_defaults(resolved);
      },
      Self::Fmt(args) => {
        args.passthrough.apply_override_input_defaults(resolved);
      },
      Self::Ci(args) => {
        args.passthrough.apply_override_input_defaults(resolved);
      },
      Self::Test(args) => {
        args.passthrough.apply_override_input_defaults(resolved);
      },
      Self::Develop(args) => {
        args.passthrough.apply_override_input_defaults(resolved);
      },
      _ => {},
    }
  }

  /// The explicit flake-ref this invocation was given, if any  -  the
  /// first rung of `xi-binary-cache-match`'s resolution ladder.
  fn explicit_flake_ref(&self) -> Option<String> {
    let installable = match self {
      Self::Os(args) => args.installable(),
      Self::Home(args) => args.installable(),
      Self::Darwin(args) => args.installable(),
      Self::System(args) => args.installable(),
      Self::Build(args) => Some(&args.installable),
      _ => None,
    };
    installable
      .and_then(xi_core::installable::InstallableArgs::explicit_flake_ref)
      .map(str::to_owned)
  }

  /// Resolve the git-remote / flake-ref match candidate for this
  /// invocation (`xi-binary-cache-match`) and apply its effects:
  /// thread the candidate into the embedded `CacheArgs` so push-side
  /// matching sees it, and inject the matched targets' `pull_url` +
  /// resolved public key into every embedded build-passthrough struct
  /// as additive `extra-substituters`/`extra-trusted-public-keys`
  /// (`xi-binary-cache-targets`' pull-as-flags requirement).
  pub fn apply_cache_pull_config(&mut self, cache_config: &CacheConfig) {
    let explicit_flake_ref = self.explicit_flake_ref();
    let git_remote = std::env::current_dir().ok().and_then(|cwd| {
      xi_develop::flake_detect::find_flake_root(&cwd)
        .and_then(|root| xi_core::cache_match::git_remote_origin_url(&root))
    });
    let candidate = xi_core::cache_match::resolve_candidate(
      explicit_flake_ref.as_deref(),
      git_remote.as_deref(),
    );

    let selected = xi_core::cache_match::select_targets(
      &cache_config.targets,
      candidate.as_deref(),
    );
    let mut substituters = Vec::new();
    let mut trusted_public_keys = Vec::new();
    for target in selected {
      if let Some(url) = &target.pull_url {
        substituters.push(url.clone());
      }
      if let Some(key) = xi_core::cache::resolve_pull_public_key(target) {
        trusted_public_keys.push(key);
      }
    }

    if let Some(cache) = self.cache_args_mut() {
      cache.set_match_candidate(candidate);
    }

    if let Some(passthrough) = match self {
      Self::Os(args) => args.build_passthrough_mut(),
      Self::Home(args) => args.build_passthrough_mut(),
      Self::Darwin(args) => args.build_passthrough_mut(),
      Self::System(args) => args.build_passthrough_mut(),
      Self::Deploy(args) => Some(&mut args.passthrough),
      _ => None,
    } {
      passthrough.apply_cache_pull_flags(
        substituters.clone(),
        trusted_public_keys.clone(),
      );
    }

    if let Self::Build(args) = self {
      args
        .passthrough
        .apply_cache_pull_flags(substituters, trusted_public_keys);
    }
  }

  /// Apply locate defaults from config.toml to the run command.
  /// Config values are lowest priority (CLI > env > config).
  pub const fn apply_locate_config(
    &mut self,
    locate_config: &crate::config::LocateConfig,
  ) {
    if let Self::Run(args) = self
      && args.cache_level.is_none()
    {
      args.cache_level = Some(locate_config.cache_level);
    }
  }

  /// Apply the repl theme default from config.toml to `xi repl`.
  /// Config values are lowest priority (CLI > config).
  pub const fn apply_repl_config(
    &mut self,
    repl_config: &crate::config::ReplConfig,
  ) {
    if let Self::Repl(args) = self
      && args.theme.is_none()
    {
      args.theme = Some(repl_config.theme);
    }
  }

  /// Run the selected subcommand.
  ///
  /// # Errors
  ///
  /// Returns an error if required Nix features are unavailable or if the
  /// selected subcommand fails.
  pub fn run(self, elevation: ElevationStrategy) -> Result<()> {
    // Check features specific to this command
    let requirements = self.get_feature_requirements();
    requirements.check_features()?;

    match self {
      Self::Os(args) => args.run(elevation),
      Self::Home(args) => args.run(),
      Self::Darwin(args) => args.run(elevation),
      Self::System(args) => args.run(elevation),
      Self::Build(args) => args.run(),
      Self::Check(args) => args.run(),
      Self::Run(args) => args.run(),
      Self::Fmt(args) => args.run(),
      Self::FlakeShow(args) => args.run(),
      Self::Develop(args) => args.run(),
      Self::Init(args) => args.run(),
      Self::Update(args) => args.run(),
      Self::Ci(args) => args.run(),
      Self::Lib(args) => args.run(),
      Self::Test(args) => args.run(),
      Self::Doctor(args) => args.run(),
      Self::Deploy(args) => crate::deploy::run(&args, &elevation),
      Self::Agent(args) => xi_agent::run(args),
      Self::Search(args) => args.run(),
      Self::Repl(args) => args.run(),
      Self::Vm(args) => xi_vm::vm::run(args),
      Self::Auth(args) => xi_auth::run(&args),
      Self::Switch => crate::sources::verbless_switch(),
      Self::Cache(proxy) => proxy.run(),
      Self::Clean(proxy) => proxy.command.run(elevation),
      Self::Nix(args) => args.run(),
      Self::Completions(args) => {
        args.run();
        Ok(())
      },
    }
  }
}

impl CompletionsArgs {
  /// Emit shell completions for the selected shell.
  ///
  /// # Panics
  ///
  /// Cannot panic in practice: the `Nushell` variant returns before the
  /// `unreachable!()`, and every remaining variant maps to a built-in
  /// `clap_complete` shell whose registration is always registered.
  #[allow(clippy::unreachable, clippy::expect_used)]
  pub fn run(&self) {
    let mut cmd = Main::command();
    if matches!(self.shell, CompletionShell::Nushell) {
      clap_complete::generate(
        clap_complete_nushell::Nushell,
        &mut cmd,
        "xi",
        &mut io::stdout(),
      );
      return;
    }

    // Emit a *dynamic* registration script so completions call back into xi
    // at completion time. This is required for `ArgValueCompleter`-based
    // completers (e.g. package/devShell/config name completion) to work —
    // the static AOT generator falls back to `_default` (file completion)
    // for those args.
    let shell_name = match self.shell {
      CompletionShell::Bash => "bash",
      CompletionShell::Elvish => "elvish",
      CompletionShell::Fish => "fish",
      CompletionShell::PowerShell => "powershell",
      CompletionShell::Zsh => "zsh",
      CompletionShell::Nushell => unreachable!("handled above"),
    };
    let shells = clap_complete::env::Shells::builtins();
    let completer = shells
      .completer(shell_name)
      .expect("built-in shell completer");
    let _ = completer.write_registration(
      "COMPLETE",
      "xi",
      "xi",
      "xi",
      &mut io::stdout(),
    );
  }
}

#[cfg(test)]
mod tests {
  use clap::Parser;
  use xi_core::args::CacheTarget;

  use super::*;
  use crate::config::CacheConfig;

  fn parse_deploy(args: &[&str]) -> XiCommand {
    Main::try_parse_from(std::iter::once("xi").chain(args.iter().copied()))
      .expect("parses")
      .command
  }

  fn example_cache_config() -> CacheConfig {
    CacheConfig {
      targets: vec![CacheTarget {
        name: "dauliac-r2".to_owned(),
        default: true,
        push_url: Some("s3://bucket".to_owned()),
        ..CacheTarget::default()
      }],
      ..CacheConfig::default()
    }
  }

  /// `xi deploy` is a `XiCommand` variant like any of `os`/`home`/
  /// `darwin`/`system`/`build`, which `apply_cache_config` and
  /// `apply_cache_pull_config` already dispatch to - it was simply
  /// missing from both match arms, so `config.toml`'s `[cache.*]`
  /// targets never reached `DeployArgs.cache` at all and `xi deploy`
  /// silently never pushed or pulled from any configured cache.
  #[test]
  fn apply_cache_config_reaches_deploy_args() {
    let mut command = parse_deploy(&["deploy"]);

    command.apply_cache_config(&example_cache_config());

    let XiCommand::Deploy(args) = command else {
      panic!("expected Deploy");
    };
    assert_eq!(args.cache.config_targets.len(), 1, "got: {:?}", args.cache);
    assert!(xi_core::cache::is_push_configured(&args.cache));
  }

  /// Every `XiCommand` variant that can build a derivation should be
  /// reachable through [`HasCacheArgs for XiCommand`] - `xi vm build`
  /// is the newest one wired in (`xi system`/`home`/`darwin`/`os`/
  /// `build`/`deploy` already were); a future variant that forgets to
  /// add itself to that one match is the only way this gap can
  /// reappear now.
  #[test]
  fn apply_cache_config_reaches_vm_build_args() {
    let mut command = parse_deploy(&["vm", "build", "--all"]);

    command.apply_cache_config(&example_cache_config());

    let XiCommand::Vm(args) = command else {
      panic!("expected Vm");
    };
    let xi_vm::args::VmSubcommand::Build(build_args) = args.subcommand else {
      panic!("expected Build");
    };
    assert_eq!(
      build_args.cache.config_targets.len(),
      1,
      "got: {:?}",
      build_args.cache
    );
    assert!(xi_core::cache::is_push_configured(&build_args.cache));
  }

  /// `xi vm list` has nothing to push - [`HasCacheArgs::cache_args_mut`]
  /// must return `None` for it rather than panicking on a subcommand
  /// that carries no `CacheArgs` at all.
  #[test]
  fn apply_cache_config_is_a_noop_for_vm_list() {
    let mut command = parse_deploy(&["vm", "list"]);
    command.apply_cache_config(&example_cache_config());
    // No assertion beyond "did not panic": VmSubcommand::List carries
    // no cache args, so apply_cache_config has nothing to do.
  }
}
