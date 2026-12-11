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

// SC-ODS-019: clap's built-in `help` subcommand stays enabled, so `xi help`
// and `xi help <cmd>` work and agree with `xi --help` / `xi <cmd> --help`.
#[derive(Subcommand, Debug)]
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
  /// Report one package: what it provides, its outputs and its licence
  ///
  /// Every fact `PackageSearchResult` already carries, which until now
  /// no surface rendered.
  ///
  /// Beside `Search` rather than inside it, because the two answer
  /// different questions. Search answers "which packages match this
  /// word" and has no subject; this answers "tell me about this one" and
  /// has exactly one, which is why one renders an inventory and the
  /// other a `status.report`. See
  /// `openspec/changes/xi-package-verbs/design.md` section 6: this verb
  /// is first in that change because it mutates nothing, it forces the
  /// size value every later section needs, and it spends the four fields
  /// `PackageSearchResult` has been deserialising and discarding on
  /// every query.
  Info(xi_search::args::InfoArgs),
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
  ("Per-scope ops", &["os", "home", "darwin", "system"]),
  ("Flake ops", &[
    "build", "check", "run", "fmt", "show", "init", "update", "ci", "lib",
    "test", "doctor",
  ]),
  ("Deployment", &["deploy"]),
  ("Development", &["develop", "search", "info", "repl", "vm"]),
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
      // No flake is read: the answer comes from search.nixos.org, so a
      // host with no flake at all can still ask what a package is.
      | Self::Info(..)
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

    // Carry the removed config key into the removed flag's field, so
    // whichever spelling an operator still has is warned about ONCE, by
    // the two commands that ever honoured it. Warning from the config
    // load instead would fire on every xi invocation, including
    // `--json` ones whose callers parse the stream.
    let carried = build_config.ci_backend.clone();
    let carry = |field: &mut xi_flake::args::RemovedBackend| {
      if field.is_none() {
        field.clone_from(&carried);
      }
    };

    // `apply_ci_backend` stood here, and it is the whole of `xi-6jes`:
    // it promoted `[build] ci_backend` into an explicit choice, which
    // made `resolve_backend` take its first arm and never probe `$PATH`,
    // so a missing nix-fast-build was a hard failure instead of a
    // fallback. The bug is deleted rather than fixed, because with one
    // build path there is no selection left to get wrong.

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
        carry(&mut args.backend);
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
        carry(&mut args.backend);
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
  ///
  /// It also *reports* what it resolved when it resolved nothing, which
  /// it did not do before: see [`PullConfigReport`] for the three
  /// different causes of an empty list and why they do not share one
  /// sentence.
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
    let mut unmet = Vec::new();
    for target in selected {
      if let Some(url) = &target.pull_url {
        substituters.push(url.clone());
      } else {
        // Named rather than dropped. This `else` is the whole of the
        // proposal's first silence: a matched target with no `pull_url`
        // left the list one element shorter and said nothing, so the
        // operator inferred the omission from a tree that rebuilt from
        // source.
        unmet.push(xi_core::sources::cache_prestage::pull_not_configured_note(
          &target.name,
          target.is_configured(),
        ));
      }
      if let Some(key) = xi_core::cache::resolve_pull_public_key(target) {
        trusted_public_keys.push(key);
      }
    }

    // Decided before `candidate` is moved into the push-side args below,
    // and emitted after the flags are applied, so nothing is said about a
    // list this invocation never consults.
    let report = PullConfigReport::resolve(
      candidate.as_deref(),
      cache_config.targets.len(),
      &substituters,
      unmet,
    );

    if let Some(cache) = self.cache_args_mut() {
      cache.set_match_candidate(candidate);
    }

    // Reported only where the list would have been used. This function
    // runs for every invocation, `xi cache status` and `xi vm list`
    // included, and a cache warning on a verb that spawns no build would
    // be noise about a list nothing read - the spec's own scenario is
    // "xi resolves pull config *for a build*".
    if self.apply_cache_pull_flags(substituters, trusted_public_keys) {
      report.emit();
    }
  }

  /// Hand the resolved pull flags to whichever embedded
  /// build-passthrough struct this invocation has, and answer whether it
  /// had one.
  ///
  /// The answer is what decides whether an empty resolution is worth
  /// saying out loud, and it is returned from the one place that knows
  /// rather than re-derived from the variant: `xi os info` is an `Os`
  /// invocation with no passthrough at all, so a `matches!` over the
  /// variants would warn about a list that verb never consults.
  ///
  /// The two arms are mutually exclusive - `Build` is the `_ => None` of
  /// the first match - which is what lets each take the vectors by value.
  /// They were cloned for both arms before, so that one of two arms could
  /// have them.
  fn apply_cache_pull_flags(
    &mut self,
    substituters: Vec<String>,
    trusted_public_keys: Vec<String>,
  ) -> bool {
    if let Some(passthrough) = match self {
      Self::Os(args) => args.build_passthrough_mut(),
      Self::Home(args) => args.build_passthrough_mut(),
      Self::Darwin(args) => args.build_passthrough_mut(),
      Self::System(args) => args.build_passthrough_mut(),
      Self::Deploy(args) => Some(&mut args.passthrough),
      _ => None,
    } {
      passthrough.apply_cache_pull_flags(substituters, trusted_public_keys);
      return true;
    }

    if let Self::Build(args) = self {
      args
        .passthrough
        .apply_cache_pull_flags(substituters, trusted_public_keys);
      return true;
    }

    false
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
      // `xi-nixos` has no arm of its own: `xi os info` is reached
      // through here, and it is the one settled view in that family.
      // The renderer is built here for the same reason every arm below
      // builds it here, and `xi-nixos` no longer constructs a `Plain`
      // for a terminal whose capabilities were already measured.
      //
      // The second thing handed down here is the live region, for the
      // same reason and by the same rule: `xi os`, `xi home` and
      // `xi darwin` each submit the `nix build` that realises a system
      // closure, which is the same submission `xi build` draws, so they
      // draw it the same way rather than each inventing a surface.
      Self::Os(args) => {
        let mut driver = crate::live::Driver::open(sink);
        args.run(
          elevation,
          sink,
          &crate::live::renderer(),
          driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
      Self::Home(args) => {
        let mut driver = crate::live::Driver::open(sink);
        args.run(
          sink,
          driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
      Self::Darwin(args) => {
        let mut driver = crate::live::Driver::open(sink);
        args.run(
          elevation,
          sink,
          driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
      // No region, and the omission is measured rather than forgotten:
      // this head's build is elevated unconditionally
      // (`crates/xi/src/system/mod.rs`), so `Build::run` returns into
      // `sudo` and never reaches the parsed stream a region reads. Bead
      // xi-jyx8 owns that path.
      Self::System(args) => args.run(elevation, sink),
      // The verbs that submit a `nix` build and so have a dependency
      // graph to draw. The region is opened here, at the composition
      // root, because `xi-live` is a renderer and no other crate may
      // name one. `Driver::open` returns `None` on a pipe, a file or a
      // CI log, and that path is byte-for-byte what these arms did
      // before.
      Self::Build(args) => {
        let mut driver = crate::live::Driver::open(sink);
        args.run_live(
          sink,
          driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
      // Also names who spawns, which `Build` hides inside `xi-flake`:
      // `check` has three submitting sites and the port is what lets a
      // fixture prove the region reaches all three.
      Self::Check(args) => {
        let mut driver = crate::live::Driver::open(sink);
        args.run(
          sink,
          &xi_flake::submit::Spawn,
          driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
      Self::Run(args) => args.run(sink),
      Self::Fmt(args) => args.run(sink),
      Self::FlakeShow(args) => args.run(sink, &crate::live::renderer()),
      // The verb that first wired a settled renderer, and the seam
      // the three `xi-flake` arms above and below now copy (`show`,
      // `lib`, `doctor`, bead xi-nrwd.2.1.1). It is the same seam
      // `Self::Build` uses for the live region one line up: the root
      // constructs it from the capability cascade and hands it down
      // as a trait object, so no consumer names a renderer and none
      // can tell which it was given.
      //
      // The region is handed down unconditionally, as on every other
      // arm. Only the bare verb prebuilds the devshell, and a region the
      // other ten never feed costs nothing: rows are reserved as a
      // number, and the first byte reaches the terminal with the first
      // frame.
      Self::Develop(args) => {
        let mut driver = crate::live::Driver::open(sink);
        args.run(
          sink,
          &crate::live::renderer(),
          driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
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
      Self::Lib(args) => args.run(sink, &crate::live::renderer()),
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
      // `--capabilities` reports the cascade, and the cascade's inputs
      // are process state, so the view is built here and handed over.
      // `xi-flake` may no more read `TERM` than it may name a renderer.
      Self::Doctor(args) => {
        args.run(
          sink,
          &crate::live::renderer(),
          &crate::live::capability_report(&crate::live::environment()),
        )
      },
      // The same region the `Os`, `Home` and `Darwin` arms get, because
      // `xi deploy --local` dispatches those same `Switch` subcommands
      // and so reaches the same `execute_build`. Opened here rather than
      // in `crate::deploy` for the usual reason: `xi-live` is a renderer
      // and only this file may name one.
      Self::Deploy(args) => {
        let mut driver = crate::live::Driver::open(sink);
        crate::deploy::run(
          &args,
          &elevation,
          sink,
          &mut driver
            .as_mut()
            .map(|d| d as &mut dyn xi_core::nixlog::Monitor),
        )
      },
      Self::Agent(args) => xi_agent::run(args, sink),
      Self::Search(args) => args.run(sink),
      Self::Info(args) => args.run(sink),
      Self::Repl(args) => args.run(sink),
      Self::Vm(args) => xi_vm::vm::run(args, sink, &crate::live::renderer()),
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

/// What [`XiCommand::apply_cache_pull_config`] resolved, when what it
/// resolved was nothing.
///
/// # Why this exists at all
///
/// `cache_match`'s own module header ends "nothing is selected and the
/// caller is expected to warn". This is that caller, and it never did:
/// the reproduction in
/// `openspec/changes/xi-binary-cache-pull/proposal.md` had one
/// `[cache.*]` target, no `pull_url` on it, an empty substituter list
/// out of this function, no `--option extra-substituters` on the
/// subprocess, and not one word anywhere. The whole
/// `cargo-package-*` tree then rebuilt from source while the live view
/// listed `localhost` and `cache.nixos.org` as the only hosts it had.
///
/// # Why four variants and not a boolean
///
/// "No substituter resolved" has three different causes and they need
/// three different sentences. Nothing configured is not a problem and
/// must not shout (it is the state of every machine that has never heard
/// of `[cache.*]`). A configured target that matched nothing is the
/// `cache_match` header's own case, and the remedy is a `match` pattern
/// or `default = true`. A target that matched and named no `pull_url` is
/// the proposal's case, and the remedy is a `pull_url`. Collapsing them
/// would print the wrong remedy two times out of three.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PullConfigReport {
  /// At least one substituter resolved, so there is nothing to report.
  Resolved,
  /// No `[cache.*]` target is configured. An empty list is the correct
  /// answer to a question nobody asked.
  NotConfigured(String),
  /// Targets are configured and none of them matched this invocation's
  /// candidate.
  Unmatched(String),
  /// Targets matched and none of them names a `pull_url`.
  Unmet {
    /// The headline: the candidate, and the empty result.
    summary: String,
    /// One line per matched target that contributed nothing.
    targets: Vec<String>,
  },
}

impl PullConfigReport {
  /// Which of the four this invocation is.
  fn resolve(
    candidate: Option<&str>,
    configured: usize,
    substituters: &[String],
    unmet: Vec<String>,
  ) -> Self {
    if !substituters.is_empty() {
      return Self::Resolved;
    }
    let candidate = Self::describe(candidate);
    if configured == 0 {
      return Self::NotConfigured(format!(
        "[cache] no pull substituter for {candidate}: no [cache.*] target is \
         configured, so there is nothing to add"
      ));
    }
    if unmet.is_empty() {
      return Self::Unmatched(format!(
        "[cache] no pull substituter for {candidate}: {configured} [cache.*] \
         target(s) are configured and none of them matches it; add a `match` \
         pattern or `default = true` to the one that should"
      ));
    }
    Self::Unmet {
      summary: format!(
        "[cache] no pull substituter for {candidate}: every matching \
         [cache.*] target is configured for push only, so this build reads \
         only the substituters nix.conf and the flake already declare; run \
         `xi cache doctor`"
      ),
      targets: unmet
        .into_iter()
        .map(|note| format!("[cache] {note}"))
        .collect(),
    }
  }

  /// The resolved match candidate, named - which is the half of the
  /// report that makes it actionable.
  ///
  /// A missing candidate is spelled out rather than left as an absence,
  /// because "xi matched nothing" and "xi had nothing to match against"
  /// send the operator to different files: the first to `config.toml`'s
  /// `match` patterns, the second to `git remote -v`.
  fn describe(candidate: Option<&str>) -> String {
    candidate.map_or_else(
      || {
        "no match candidate (no flake-ref on the command line and no git \
         remote for this checkout)"
          .to_owned()
      },
      |candidate| format!("'{candidate}'"),
    )
  }

  /// What to say, in order. Empty when there is nothing to say.
  fn lines(&self) -> Vec<String> {
    match self {
      Self::Resolved => Vec::new(),
      Self::NotConfigured(line) | Self::Unmatched(line) => {
        vec![line.clone()]
      },
      Self::Unmet { summary, targets } => {
        let mut lines = vec![summary.clone()];
        lines.extend(targets.iter().cloned());
        lines
      },
    }
  }

  /// Whether this is the operator's problem or merely a fact.
  ///
  /// The task's own rule - warn when at least one `[cache.*]` target is
  /// configured, debug when none is - as a property of the value rather
  /// than a choice made at the macro call, so it can be asserted without
  /// capturing a log.
  const fn is_warning(&self) -> bool {
    matches!(self, Self::Unmatched(_) | Self::Unmet { .. })
  }

  /// Say it.
  fn emit(&self) {
    for line in self.lines() {
      if self.is_warning() {
        tracing::warn!("{line}");
      } else {
        tracing::debug!("{line}");
      }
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

/// The reporting half of [`XiCommand::apply_cache_pull_config`], which
/// is the half that can be asserted without a git checkout, a flake or
/// a `nix`.
///
/// Every case here resolves to an *empty* substituter list, because an
/// empty list is the only thing this type has an opinion about - and
/// because the empty list reaching a build in silence is the defect the
/// whole change was reported for.
#[cfg(test)]
mod pull_config_report_tests {
  use super::PullConfigReport;

  /// The proposal's own target: `provider`, `bucket`, `credentials`,
  /// and no `pull_url`.
  fn push_only() -> Vec<String> {
    vec![xi_core::sources::cache_prestage::pull_not_configured_note(
      "dauliac-r2",
      true,
    )]
  }

  // 9.4, the reproduction: the candidate and the target are both named.
  #[test]
  fn a_push_only_target_is_warned_about_by_name_with_its_candidate() {
    let report = PullConfigReport::resolve(
      Some("github.com/dauliac/xi"),
      1,
      &[],
      push_only(),
    );

    assert!(
      report.is_warning(),
      "a target was configured, so the empty list is the operator's problem"
    );
    let lines = report.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("github.com/dauliac/xi"), "{:?}", lines[0]);
    assert!(lines[1].contains("dauliac-r2"), "{:?}", lines[1]);
    assert!(
      lines[1].contains("pull not configured"),
      "the sentence is `pull_not_configured_note`'s, not a second        \
       spelling: {:?}",
      lines[1]
    );
  }

  // 9.4: debug when none is configured.
  #[test]
  fn nothing_configured_is_a_fact_rather_than_a_warning() {
    let report =
      PullConfigReport::resolve(Some("github.com/dauliac/xi"), 0, &[], vec![]);

    assert!(
      !report.is_warning(),
      "a machine that never heard of [cache.*] is not misconfigured"
    );
    let lines = report.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("github.com/dauliac/xi"), "{:?}", lines[0]);
  }

  #[test]
  fn a_resolved_substituter_says_nothing_at_all() {
    let report = PullConfigReport::resolve(
      None,
      1,
      &["https://cache.example.com".to_owned()],
      vec![],
    );

    assert_eq!(report, PullConfigReport::Resolved);
    assert!(report.lines().is_empty(), "nothing went wrong");
  }

  // `cache_match`'s header names this case specifically: nothing
  // matched, and the caller is expected to warn.
  #[test]
  fn a_configured_target_that_matched_nothing_is_warned_about_differently() {
    let report =
      PullConfigReport::resolve(Some("github.com/other/repo"), 2, &[], vec![]);

    assert!(report.is_warning());
    let first = report.lines().first().cloned().unwrap_or_default();
    assert!(first.contains("none of them matches"), "{first}");
    assert!(
      first.contains("default = true"),
      "the remedy for an unmatched target is a pattern, not a pull_url:        {first}"
    );
    assert!(
      !first.contains("pull_url"),
      "that is the other case's remedy: {first}"
    );
  }

  #[test]
  fn an_unresolved_candidate_is_spelled_out_rather_than_left_absent() {
    let report = PullConfigReport::resolve(None, 1, &[], push_only());

    let first = report.lines().first().cloned().unwrap_or_default();
    assert!(first.contains("no match candidate"), "{first}");
    assert!(
      first.contains("git remote"),
      "`git remote -v` is the file to look at, and the message has to say        so: {first}"
    );
  }
}
