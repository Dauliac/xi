use std::{io, path::PathBuf};

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_verbosity_flag::InfoLevel;
use xi_core::{
  args::{HasBuildArgs, HasCacheArgs, HasInstallableArgs},
  checks::{FeatureRequirements, NoFeatures},
  command::ElevationStrategy,
  sink::Sink,
  usage_view::Depth,
};
use xi_nixos;
use xi_view::{
  Block,
  Renderer as _,
  Report,
  Subject,
  SubjectKind,
  View,
  ViewName,
};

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

  #[command(subcommand)]
  pub command: XiCommand,
}

// SC-ODS-019: clap's built-in `help` subcommand stays enabled, so `xi help`
// and `xi help <cmd>` work and agree with `xi --help` / `xi <cmd> --help`.
#[derive(Subcommand, Debug)]
pub enum XiCommand {
  // -- Config mgmt --
  // `nixos` is the spelling the xi-sources-model scope table uses;
  // `os` stays the primary name.
  #[command(alias = "nixos")]
  Os(xi_nixos::args::OsArgs),
  Home(xi_home::args::HomeArgs),
  Darwin(xi_darwin::args::DarwinArgs),
  System(crate::system::args::SystemArgs),
  /// Rejected on purpose: names the four concrete switch verbs.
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
  /// Resolve and activate: the one verb that replaces `os switch`,
  /// `home switch`, `darwin switch`, `system switch`, and `push`.
  ///
  /// `deploy-legacy` and `push` (xi-fxgx.5.2's other two deprecated
  /// verbs) are removed from the CLI entirely (xi-fxgx.5.4, past the
  /// deprecation window); `push`'s orchestration logic itself stays,
  /// since `xi deploy`'s fleet-rollout decision dispatches straight
  /// into `xi_deploy::push::orchestrate::run` without going through
  /// this enum.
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
/// app-wide `subcommand_help_heading`), so [`help_view`] hands this table
/// to [`xi_core::usage_view::usage_of_grouped`], which files each
/// subcommand into the group that names it and turns each group into a
/// `FlagGroup` of the one `UsageBlock`. Keep it in sync with the
/// `// -- Group --` comments on [`XiCommand`] above - those comments are
/// what a human reads when adding a command; this table is what the view
/// reads, and `bdd_help_usage` fails the build when the two disagree in
/// either direction.
///
/// A command this table does not name is not lost: it lands in a
/// trailing `Commands` group of its own, visibly unfiled. The textual
/// splicer this replaced gave it whatever heading happened to precede
/// it, which misfiled it and looked deliberate.
///
/// `help` is clap's own synthetic subcommand rather than an arm of
/// [`XiCommand`], and it is named here anyway: it is a command an
/// operator can type, and "Other" is where it belongs.
///
/// `pub` so `bdd_help_usage` can read it. Drift has two directions and
/// the rendered page only shows one of them: a command missing from the
/// table is visible on the page (it lands under `Commands`), but a name
/// in the table with no command behind it is SKIPPED by
/// `usage_view::commands` and leaves no trace at all. Asserting the
/// second direction needs the table itself, not its rendering.
pub const COMMAND_GROUPS: &[(&str, &[&str])] = &[
  ("Config mgmt", &["os", "home", "darwin", "system"]),
  ("Flake ops", &[
    "build", "check", "run", "fmt", "show", "init", "update", "ci", "lib",
    "test", "doctor",
  ]),
  ("Deployment", &["deploy"]),
  ("Development", &["develop", "search", "repl", "vm"]),
  ("Agentic", &["agent", "auth"]),
  ("Other", &["cache", "clean", "nix", "completions", "help"]),
];

/// The top-level `xi` help page, as a `help.usage` view.
///
/// Task 8.3. The page used to be clap's own long help with
/// `"  [{group}]"` lines spliced into its `Commands:` block; it is now
/// the same view a subcommand's `--help` is, differing only in that its
/// command list is filed into [`COMMAND_GROUPS`] instead of arriving as
/// one list. One vocabulary for one surface, which is what the root page
/// was the last holdout against.
///
/// # What this page no longer carries
///
/// clap's `help_template` opened with `{name} {version}`, so the root
/// page - and only the root page, since `propagate_version` is off -
/// printed the build's version. `UsageBlock` does not model a version
/// and `Subject` carries only a kind and a name, so the line is gone
/// rather than hand-joined into the subject's name. `xi --version` is
/// unaffected. Recorded rather than quietly dropped; closing it is an
/// additive `Subject` field in the facade, which this change does not
/// own.
///
/// No worked examples: [`crate::help::examples_for`] has none filed
/// under `xi`, and a root-page example assembled from the command list
/// would be a guess presented as documentation.
#[must_use]
pub fn help_view(depth: xi_core::usage_view::Depth) -> View {
  let mut cmd = <Main as CommandFactory>::command();
  // `Command::command()` augments args and subcommands but never runs
  // clap's build pass, so without this the synthetic `help` subcommand
  // is not there to be filed and `COMMAND_GROUPS` would list a name
  // nothing matches. Same reason `help::target` forces it.
  cmd.build();
  let usage = xi_core::usage_view::usage_of_grouped(
    &mut cmd,
    Vec::new(),
    depth,
    COMMAND_GROUPS,
  );
  View::report(
    ViewName::HelpUsage,
    Report::new()
      .about(Subject::new(SubjectKind::Command, cmd.get_name()))
      .with(Block::Usage(usage)),
  )
}

/// The top-level `xi` help, drawn.
///
/// `Depth::Full` unconditionally, which keeps today's behaviour: `xi -h`
/// and `xi --help` are both intercepted at the same site in
/// [`crate::main`] and that site cannot tell them apart without being
/// handed argv. `-h` therefore does not yet collapse the root page the
/// way it collapses a subcommand's; [`help_view`] takes the depth so
/// that stays a one-line change at the call site rather than a reshape
/// here.
///
/// Through [`crate::live::renderer`], which is the composition root's
/// one answer to "how should output look". The alternative - `Plain` -
/// is the conformance renderer, and using it for a page an operator
/// reads on a terminal that has just been measured is exactly what bead
/// `xi-dqc4` forbids.
#[must_use]
pub fn grouped_help() -> String {
  crate::live::renderer().render_to_string(&help_view(Depth::Full))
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
  pub fn apply_cache_config(&mut self, cache_config: &CacheConfig) {
    let cache = match self {
      Self::Os(args) => args.cache_args_mut(),
      Self::Home(args) => args.cache_args_mut(),
      Self::Darwin(args) => args.cache_args_mut(),
      Self::System(args) => args.cache_args_mut(),
      Self::Build(args) => Some(&mut args.cache),
      _ => None,
    };

    if let Some(cache) = cache {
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

    // Flake commands: use xi-flake's NixPassthroughArgs directly
    match self {
      Self::Build(args) => {
        apply_ci_backend(&mut args.backend);
        apply_flake(&mut args.passthrough);
      },
      Self::Check(args) => {
        apply_flake(&mut args.passthrough);
      },
      Self::Run(args) => {
        apply_flake(&mut args.passthrough);
      },
      Self::Fmt(args) => {
        apply_flake(&mut args.passthrough);
      },
      Self::Ci(args) => {
        apply_ci_backend(&mut args.backend);
        apply_flake(&mut args.passthrough);
      },
      Self::Test(args) => {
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
      Self::Build(_) | Self::Ci(_) | Self::Test(_) => Some((K::Build, None)),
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

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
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
  fn override_input_pairs(&self) -> Option<Vec<String>> {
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

    if let Some(cache) = match self {
      Self::Os(args) => args.cache_args_mut(),
      Self::Home(args) => args.cache_args_mut(),
      Self::Darwin(args) => args.cache_args_mut(),
      Self::System(args) => args.cache_args_mut(),
      Self::Build(args) => Some(&mut args.cache),
      _ => None,
    } {
      cache.set_match_candidate(candidate);
    }

    if let Some(passthrough) = match self {
      Self::Os(args) => args.build_passthrough_mut(),
      Self::Home(args) => args.build_passthrough_mut(),
      Self::Darwin(args) => args.build_passthrough_mut(),
      Self::System(args) => args.build_passthrough_mut(),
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
  /// `sink` is the process's one [`Sink`], constructed by
  /// [`crate::main`] and handed down from here. This match is the seam
  /// task 15.3 of `openspec/changes/xi-output-design-system/tasks.md`
  /// names: every arm that writes to a stream receives the sink rather
  /// than constructing one, so "exactly one site constructs a renderer"
  /// is a property of the call graph and not of a convention. An arm
  /// that takes no `sink` writes nothing to a stream at all; giving it
  /// one anyway would say it does.
  ///
  /// # Errors
  ///
  /// Returns an error if required Nix features are unavailable or if the
  /// selected subcommand fails.
  pub fn run(self, elevation: ElevationStrategy, sink: &Sink) -> Result<()> {
    // Check features specific to this command
    let requirements = self.get_feature_requirements();
    requirements.check_features()?;

    match self {
      Self::Os(args) => args.run(elevation, sink),
      Self::Home(args) => args.run(sink),
      Self::Darwin(args) => args.run(elevation, sink),
      Self::System(args) => args.run(elevation, sink),
      // The one verb wired to the live region so far. The region is
      // opened here, at the composition root, because `xi-live` is a
      // renderer and no other crate may name one. `Driver::open` returns
      // `None` on a pipe, a file or a CI log, and that path is
      // byte-for-byte what this arm did before.
      Self::Build(args) => {
        let mut driver = crate::live::Driver::open(sink);
        args.run_live(
          sink,
          driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
      Self::Check(args) => args.run(sink),
      Self::Run(args) => args.run(sink),
      Self::Fmt(args) => args.run(sink),
      Self::FlakeShow(args) => args.run(sink),
      // The first verb wired to a settled renderer, which is the
      // same seam `Self::Build` uses for the live region one line
      // up: the root constructs it from the capability cascade and
      // hands it down as a trait object, so no consumer names a
      // renderer and none can tell which it was given.
      Self::Develop(args) => args.run(sink, &crate::live::renderer()),
      Self::Init(args) => args.run(),
      Self::Update(args) => args.run(),
      // The second verb wired to the live region. Same shape as the
      // Build arm above and for the same reason: `xi-live` is a renderer
      // and only this file may name one. `StepDriver::open` answers
      // `None` on a pipe, a file or a CI log, and that path renders
      // `pipeline.ci` through the sink instead, which is byte-for-byte
      // what this arm did before.
      Self::Ci(args) => {
        let mut board = crate::live::StepDriver::open(sink);
        args.run_live(
          sink,
          board
            .as_mut()
            .map(|b| b as &mut dyn xi_core::steps::StepBoard),
        )
      },
      Self::Lib(args) => args.run(sink),
      // The third verb wired to the live region, with one condition the
      // other two do not have. `xi test --watch` runs an endless loop
      // that clears the screen on every file change, so a region would
      // lose rows it still believes it owns and would never reach a
      // `finish`. The region is therefore not opened in watch mode, and
      // `xi test` falls back to the append-only board, which survives a
      // clear because it is scrollback.
      Self::Test(args) => {
        let mut board = if args.watch {
          None
        } else {
          crate::live::StepDriver::open(sink)
        };
        args.run_live(
          sink,
          board
            .as_mut()
            .map(|b| b as &mut dyn xi_core::steps::StepBoard),
        )
      },
      Self::Doctor(args) => args.run(sink),
      Self::Deploy(args) => crate::deploy::run(&args, &elevation, sink),
      Self::Agent(args) => xi_agent::run(args, sink),
      Self::Search(args) => args.run(sink),
      Self::Repl(args) => args.run(sink),
      Self::Vm(args) => xi_vm::vm::run(args, sink),
      Self::Auth(args) => xi_auth::run(&args),
      Self::Switch => crate::sources::verbless_switch(),
      Self::Cache(proxy) => proxy.run(sink),
      Self::Clean(proxy) => proxy.command.run(elevation, sink),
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
