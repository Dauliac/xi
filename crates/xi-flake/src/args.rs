use std::path::PathBuf;

use clap::Args;
use clap_complete::engine::ArgValueCompleter;
use xi_core::{complete, installable::InstallableArgs};

/// The removed `--backend` flag, kept parseable for one release.
///
/// Task 2.9 of `xi-single-build-backend`, and it is the only part of
/// this change that can break a setup that works today. Clap rejects an
/// unknown long flag itself, so simply deleting the argument turns
/// `xi ci --backend nix-fast-build` in someone's CI script into a parse
/// error before xi does any work. The operator who reported `xi-6jes`
/// has that exact spelling configured, and an outage is not a migration
/// path.
///
/// So the flag still parses, is hidden from help, is ignored, and warns
/// by name when set. `xi-8igc` is what skipping this costs: `test.yaml`
/// passes `--no-nom`, a flag xi now asserts it rejects, and both switch
/// steps fail at parse.
///
/// A free `String` rather than the old `ValueEnum`: there is nothing
/// left to choose between, and accepting whatever the caller wrote means
/// the warning can name it back to them instead of clap refusing a value
/// for a flag that does nothing anyway.
///
/// The two `backend` fields spell `Option<String>` directly and do NOT
/// use this alias, which is deliberate and was measured: clap's derive
/// matches on the written type and cannot see through an alias, so
/// `backend: RemovedBackend` produced a REQUIRED argument. Plain
/// `xi build --all` then failed with "the following required arguments
/// were not provided: --backend", which is the precise outage task 2.9
/// exists to prevent, arrived at while preventing it. The alias stays as
/// the name this documentation hangs on, and the composition root uses
/// it where no derive is involved.
pub type RemovedBackend = Option<String>;

/// The warning a surviving backend setting earns.
///
/// One function so the two call sites cannot drift, and so the wording
/// is deleted in one place when the release that stops accepting the
/// flag lands.
///
/// Every spelling is named rather than only the one that was used: the
/// config key reaches this field too, through the composition root, so a
/// message that said only `--backend` would send an operator looking for
/// a flag they never typed.
#[must_use]
pub fn removed_backend_warning(value: &str) -> String {
  format!(
    "a build backend is still configured (here: {value}), and it is ignored: \
     it no longer selects anything. xi builds every flake output through its \
     own aggregate now, so there is one build path and nothing to choose. \
     Remove whichever of `--backend`, `XI_CI_BACKEND`, `[ci] backend` in \
     .xi.toml or `[build] ci_backend` in config.toml you have set; they will \
     stop being accepted in a future release."
  )
}

/// Curated set of nix flags for xi flake commands.
///
/// Only the commonly useful flags are exposed as first-class options.
/// Everything else can be passed via `-- <extra_args>` at the end.
#[derive(Debug, Default, Args)]
pub struct NixPassthroughArgs {
  /// Number of concurrent jobs Nix should run
  #[arg(long, short = 'j', env = "XI_MAX_JOBS")]
  pub max_jobs: Option<usize>,

  /// Continue building despite encountering errors
  #[arg(long, short = 'k', env = "XI_KEEP_GOING", value_parser = clap::builder::BoolishValueParser::new())]
  pub keep_going: bool,

  /// Display tracebacks on errors
  #[arg(long, short = 't', env = "XI_SHOW_TRACE", value_parser = clap::builder::BoolishValueParser::new())]
  pub show_trace: bool,

  /// Allow impure builds
  #[arg(long, env = "XI_IMPURE", value_parser = clap::builder::BoolishValueParser::new())]
  pub impure: bool,

  /// Build without internet access
  #[arg(long, env = "XI_OFFLINE", value_parser = clap::builder::BoolishValueParser::new())]
  pub offline: bool,

  /// Accept configuration from flakes
  #[arg(long, env = "XI_ACCEPT_FLAKE_CONFIG", value_parser = clap::builder::BoolishValueParser::new())]
  pub accept_flake_config: bool,

  /// Refresh flakes to the latest revision
  #[arg(long)]
  pub refresh: bool,

  /// Override a specific flake input (may be given multiple times)
  #[arg(long, number_of_values = 2, value_names = ["INPUT", "FLAKE_URL"])]
  pub override_input: Vec<String>,

  /// Set a Nix configuration option (may be given multiple times)
  #[arg(long, number_of_values = 2, value_names = ["NAME", "VALUE"])]
  pub option: Vec<String>,

  /// Substituter connection timeout in seconds (injected from config).
  /// Not a CLI flag — applied via `apply_build_defaults`.
  #[arg(skip)]
  pub connect_timeout: Option<u64>,

  /// Overrides resolved from the config cascade (global `config.toml`,
  /// `.xi.toml`, `.xi.local.toml`, `XI_OVERRIDE_INPUT`), keyed by input
  /// name and already normalized to flakerefs.
  ///
  /// Not a CLI flag  -  injected via `apply_override_input_defaults`. Kept
  /// separate from `override_input` so a `--override-input` flag can
  /// replace a configured entry by name at emission time.
  #[arg(skip)]
  pub config_override_input: std::collections::BTreeMap<String, String>,

  /// Resolved substituter URLs for every matched cache target.
  /// Injected as additive `--option extra-substituters`. Not a CLI
  /// flag; applied via `apply_cache_pull_flags`.
  #[arg(skip)]
  pub extra_substituters: Vec<String>,

  /// Resolved trusted public keys for every matched cache target.
  /// Injected as additive `--option extra-trusted-public-keys`. Not a
  /// CLI flag; applied via `apply_cache_pull_flags`.
  #[arg(skip)]
  pub extra_trusted_public_keys: Vec<String>,
}

impl NixPassthroughArgs {
  #[must_use]
  pub fn to_nix_args(&self) -> Vec<String> {
    let mut args = Vec::new();

    if let Some(jobs) = self.max_jobs {
      args.push("--max-jobs".into());
      args.push(jobs.to_string());
    }
    if self.keep_going {
      args.push("--keep-going".into());
    }
    if self.show_trace {
      args.push("--show-trace".into());
    }
    if self.impure {
      args.push("--impure".into());
    }
    if self.offline {
      args.push("--offline".into());
    }
    if self.accept_flake_config {
      args.push("--accept-flake-config".into());
    }
    if self.refresh {
      args.push("--refresh".into());
    }
    for (name, flakeref) in self.effective_override_input() {
      args.push("--override-input".into());
      args.push(name);
      args.push(flakeref);
    }
    // Inject connect-timeout before user --option pairs so explicit
    // `--option connect-timeout N` from the CLI takes precedence.
    let user_sets_timeout = self
      .option
      .chunks(2)
      .any(|pair| pair[0] == "connect-timeout");
    if !user_sets_timeout && let Some(timeout) = self.connect_timeout {
      args.push("--option".into());
      args.push("connect-timeout".into());
      args.push(timeout.to_string());
    }
    for pair in self.option.chunks(2) {
      args.push("--option".into());
      args.push(pair[0].clone());
      if pair.len() > 1 {
        args.push(pair[1].clone());
      }
    }
    if !self.extra_substituters.is_empty() {
      args.push("--option".into());
      args.push("extra-substituters".into());
      args.push(self.extra_substituters.join(" "));
    }
    if !self.extra_trusted_public_keys.is_empty() {
      args.push("--option".into());
      args.push("extra-trusted-public-keys".into());
      args.push(self.extra_trusted_public_keys.join(" "));
    }

    args
  }

  /// Apply the resolved pull configuration from every matched
  /// `[cache.<name>]` target. See
  /// `xi_core::args::NixBuildPassthroughArgs::apply_cache_pull_flags`.
  pub fn apply_cache_pull_flags(
    &mut self,
    substituters: Vec<String>,
    trusted_public_keys: Vec<String>,
  ) {
    self.extra_substituters = substituters;
    self.extra_trusted_public_keys = trusted_public_keys;
  }

  /// Apply defaults from config file. Config values only take effect
  /// when the corresponding CLI flag / env var was not provided.
  ///
  /// Priority: CLI flag > env var > config file > default
  #[allow(clippy::fn_params_excessive_bools, clippy::too_many_arguments)]
  pub const fn apply_build_defaults(
    &mut self,
    show_trace: bool,
    keep_going: bool,
    impure: bool,
    accept_flake_config: bool,
    offline: bool,
    max_jobs: Option<usize>,
    connect_timeout: Option<u64>,
  ) {
    if !self.show_trace {
      self.show_trace = show_trace;
    }
    if !self.keep_going {
      self.keep_going = keep_going;
    }
    if !self.impure {
      self.impure = impure;
    }
    if !self.accept_flake_config {
      self.accept_flake_config = accept_flake_config;
    }
    if !self.offline {
      self.offline = offline;
    }
    if self.max_jobs.is_none() {
      self.max_jobs = max_jobs;
    }
    if self.connect_timeout.is_none() {
      self.connect_timeout = connect_timeout;
    }
  }

  /// Resolve `--override-input` flags against config-derived overrides,
  /// merging by input name so a flag replaces only the entry it names and
  /// leaves the rest of the configured set applied.
  ///
  /// Sorted, so the emitted argv and the report are deterministic.
  #[must_use]
  pub fn effective_override_input(&self) -> Vec<(String, String)> {
    let mut merged: std::collections::BTreeMap<String, String> =
      self.config_override_input.clone();

    for pair in self.override_input.chunks(2) {
      if pair.len() == 2 {
        merged.insert(pair[0].clone(), pair[1].clone());
      }
    }

    merged.into_iter().collect()
  }

  /// Install overrides resolved from the config cascade.
  ///
  /// A separate method rather than a parameter on `apply_build_defaults`:
  /// that one is `pub const fn` and merges scalars by field, and a map
  /// merge cannot happen in a const fn.
  pub fn apply_override_input_defaults(
    &mut self,
    overrides: &std::collections::BTreeMap<String, String>,
  ) {
    self.config_override_input = overrides.clone();
  }
}

#[derive(Debug, Args)]
/// Build a flake output (defaults to current directory)
pub struct BuildArgs {
  #[command(flatten)]
  pub installable: InstallableArgs,

  /// Path to save the result link
  #[arg(long, short)]
  pub out_link: Option<PathBuf>,

  /// Don't create a result symlink
  #[arg(long)]
  pub no_link: bool,

  /// Only print actions, without performing them
  #[arg(long, short = 'n', alias = "dry-run")]
  pub dry: bool,

  #[command(flatten)]
  pub passthrough: NixPassthroughArgs,

  /// Build all flake outputs (packages, checks, devShells, apps,
  /// nixosConfigurations, darwinConfigurations, homeConfigurations)
  /// using devour-flake for single-evaluation efficiency
  #[arg(long)]
  pub all: bool,

  /// Recursively discover and build all subflakes.
  /// Scans for flake.nix files in subdirectories and builds each.
  /// Implies --all.
  #[arg(long, requires = "all")]
  pub recursive: bool,

  /// Removed: ignored, warns. See [`RemovedBackend`].
  #[arg(long, hide = true, env = "XI_CI_BACKEND")]
  pub backend: Option<String>,

  /// Extra arguments passed to nix build
  #[arg(last = true)]
  pub extra_args: Vec<String>,

  #[command(flatten)]
  pub cache: xi_core::args::CacheArgs,
}

impl xi_core::args::HasCacheArgs for BuildArgs {
  fn cache_args_mut(&mut self) -> Option<&mut xi_core::args::CacheArgs> {
    Some(&mut self.cache)
  }
}

#[derive(Debug, Args)]
/// Check a flake for errors (defaults to current directory)
///
/// Without arguments, checks all flake outputs.
/// With a name, builds the specific check (e.g. `xi check xi` builds
/// `.#checks.<system>.xi`).
pub struct CheckArgs {
  /// Check name or flake reference.
  /// A bare name like `xi` builds `.#checks.<system>.xi`.
  /// A path like `../other` checks that flake entirely.
  #[arg(add = ArgValueCompleter::new(complete::complete_checks))]
  pub target: Option<String>,

  #[command(flatten)]
  pub passthrough: NixPassthroughArgs,

  /// Extra arguments passed to nix flake check
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

#[derive(Debug, Args)]
/// Run a flake app, or a bare command from nixpkgs (comma-style)
///
/// Bare-name arguments walk a three-tier chain:
///   1. `.#apps.<system>.<name>` / `.#packages.<system>.<name>` in the current
///      flake (deterministic, project-local).
///   2. The flake's locked `nixpkgs` input — same nixpkgs the project builds
///      against; reproducible.
///   3. System registry `nixpkgs` (comma-style fallback, rolling).
///
/// Pass `--locate` / `-l` to force tier 3 directly. Explicit flake refs
/// (`nixpkgs#foo`, `github:...#foo`, `.#foo`) bypass the chain.
pub struct RunArgs {
  #[command(flatten)]
  pub installable: InstallableArgs,

  /// Force tier-3 locate mode: skip flake apps/packages + flake's nixpkgs,
  /// go straight to the system nixpkgs registry via nix-index.
  #[arg(long, short = 'l', env = "XI_RUN_LOCATE", value_parser = clap::builder::BoolishValueParser::new())]
  pub locate: bool,

  /// (locate mode) Open a nix shell with the package instead of running
  #[arg(long, requires = "locate")]
  pub shell: bool,

  /// (locate mode) Install the package into your nix profile
  #[arg(long, requires = "locate")]
  pub install: bool,

  /// (locate mode) Cache level: 0=disabled, 1=choice only, 2=full (default)
  #[arg(
    long,
    env = "XI_LOCATE_CACHE",
    value_name = "LEVEL",
    requires = "locate"
  )]
  pub cache_level: Option<u8>,

  #[command(flatten)]
  pub passthrough: NixPassthroughArgs,

  /// Extra arguments passed to the program
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

/// Formatter backend for `xi fmt`.
///
/// Well-known values: `auto`, `flake`, `nixfmt`, `alejandra`, `pedantix`.
/// Any other value is treated as an external command that receives `.nix`
/// file paths as arguments (Cargo-style extensibility).
#[derive(Debug, Clone)]
pub struct FmtBackend(pub String);

impl FmtBackend {
  pub const AUTO: &str = "auto";
  pub const FLAKE: &str = "flake";

  #[must_use]
  pub fn is_auto(&self) -> bool {
    self.0 == Self::AUTO
  }

  #[must_use]
  pub fn is_flake(&self) -> bool {
    self.0 == Self::FLAKE
  }

  /// Well-known backends suggested in completions.
  const WELL_KNOWN: &[&str] =
    &["auto", "flake", "nixfmt", "alejandra", "pedantix"];
}

impl Default for FmtBackend {
  fn default() -> Self {
    Self(Self::AUTO.to_string())
  }
}

impl std::fmt::Display for FmtBackend {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(&self.0)
  }
}

impl From<String> for FmtBackend {
  fn from(s: String) -> Self {
    Self(s)
  }
}

impl clap::builder::ValueParserFactory for FmtBackend {
  type Parser = FmtBackendParser;

  fn value_parser() -> Self::Parser {
    FmtBackendParser
  }
}

#[derive(Clone, Debug)]
pub struct FmtBackendParser;

impl clap::builder::TypedValueParser for FmtBackendParser {
  type Value = FmtBackend;

  fn parse_ref(
    &self,
    _cmd: &clap::Command,
    _arg: Option<&clap::Arg>,
    value: &std::ffi::OsStr,
  ) -> Result<Self::Value, clap::Error> {
    let s = value
      .to_str()
      .ok_or_else(|| clap::Error::new(clap::error::ErrorKind::InvalidUtf8))?;
    Ok(FmtBackend(s.to_string()))
  }

  fn possible_values(
    &self,
  ) -> Option<Box<dyn Iterator<Item = clap::builder::PossibleValue> + '_>> {
    Some(Box::new(
      FmtBackend::WELL_KNOWN
        .iter()
        .map(|v| clap::builder::PossibleValue::new(*v)),
    ))
  }
}

#[derive(Debug, Args)]
/// Format source code using the flake's formatter (defaults to current
/// directory)
///
/// Auto-detects the formatter: uses the flake's formatter output if declared,
/// otherwise falls back to nixfmt. Override with --backend or .xi.toml \[fmt\].
/// Any command on PATH can be used as a backend (e.g. pedantix, nixfmt,
/// alejandra).
pub struct FmtArgs {
  /// Flake reference (defaults to current directory)
  pub flake_ref: Option<String>,

  /// Formatter backend to use (any command on PATH, or "auto"/"flake")
  #[arg(long, default_value_t, env = "XI_FMT_BACKEND")]
  pub backend: FmtBackend,

  #[command(flatten)]
  pub passthrough: NixPassthroughArgs,

  /// Extra arguments passed to the formatter
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

#[derive(Debug, Args)]
/// Show the outputs of a flake (defaults to current directory)
pub struct ShowArgs {
  /// Flake reference (defaults to current directory)
  pub flake_ref: Option<String>,

  /// Output results in JSON format
  #[arg(long)]
  pub json: bool,

  /// Use raw nix flake show output instead of the compact view
  #[arg(long)]
  pub raw: bool,

  /// Show all outputs including internal/opaque ones (debug, modules, etc.)
  #[arg(long, short = 'a')]
  pub all: bool,

  /// Display tracebacks on errors
  #[arg(long, short = 't', env = "XI_SHOW_TRACE", value_parser = clap::builder::BoolishValueParser::new())]
  pub show_trace: bool,

  /// Extra arguments passed to nix flake show
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

#[derive(Debug, Args)]
/// Update flake inputs (defaults to current directory)
///
/// Without arguments, updates all inputs.
/// With input names, updates only those specific inputs.
pub struct UpdateArgs {
  /// Flake reference (defaults to current directory)
  #[arg(long, short = 'f')]
  pub flake: Option<String>,

  /// Input names to update (updates all if none specified)
  #[arg(add = ArgValueCompleter::new(complete::complete_flake_inputs))]
  pub inputs: Vec<String>,

  /// Commit the updated lock file
  #[arg(long)]
  pub commit_lock_file: bool,

  #[command(flatten)]
  pub passthrough: NixPassthroughArgs,

  /// Extra arguments passed to nix flake update
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

#[derive(Debug, Args)]
/// Initialize a flake in the current directory from a template
pub struct InitArgs {
  /// Template flake reference (e.g. templates#full, github:user/repo)
  #[arg(short = 'T', long)]
  pub template: Option<String>,

  /// Extra arguments passed to nix flake init
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

#[derive(Debug, Args)]
/// Check flake health: input freshness, nixpkgs branch, source, formatter
///
/// Analyzes flake.lock to detect stale inputs, unsupported nixpkgs branches,
/// unofficial forks, and missing formatter declarations.
/// Configure thresholds via .xi.toml \[doctor\] section.
pub struct DoctorArgs {
  /// Flake reference (defaults to current directory)
  pub flake_ref: Option<String>,

  /// Report the terminal capability cascade instead of flake health
  ///
  /// Prints the tier, the colour decision and the redraw decision, each
  /// with the reason it resolved as it did, and the inputs (`TERM`,
  /// `TERM_PROGRAM`, `XI_LIVE`, whether stderr is a terminal) that
  /// produced them. The answer to "why is there no live build tree".
  #[arg(long)]
  pub capabilities: bool,
}

#[derive(Debug, Args)]
/// Run CI pipeline: validate, then build all flake outputs
///
/// Phase 1 (parallel): lock check, eval all systems, lib eval, format check.
/// Phase 2 (sequential): build all outputs with devour-flake,
/// then build extra outputs from .xi.toml.
pub struct CiArgs {
  /// Flake reference (defaults to current directory)
  pub flake_ref: Option<String>,

  /// Skip lock file verification
  #[arg(long)]
  pub no_lock_check: bool,

  /// Skip all-systems evaluation
  #[arg(long)]
  pub no_eval: bool,

  /// Skip building (validation-only mode)
  #[arg(long)]
  pub no_build: bool,

  /// Disallow import-from-derivation during evaluation
  #[arg(long)]
  pub no_ifd: bool,

  /// Only eval/build for the current system
  #[arg(long)]
  pub current_system_only: bool,

  /// Recursively discover and validate subflakes
  #[arg(long)]
  pub recursive: bool,

  /// Skip flake health checks (input freshness, branch, source)
  #[arg(long)]
  pub no_health_check: bool,

  /// Skip eval-time tests (runTests) during validation
  #[arg(long)]
  pub no_test: bool,

  /// Skip deep evaluation of lib outputs
  #[arg(long)]
  pub no_lib_eval: bool,

  /// Only print actions, without performing them
  #[arg(long, short = 'n', alias = "dry-run")]
  pub dry: bool,

  /// Continue running CI steps after a failure instead of stopping
  #[arg(long = "continue-on-error")]
  pub continue_on_error: bool,

  /// Removed: ignored, warns. See [`RemovedBackend`].
  #[arg(long, hide = true, env = "XI_CI_BACKEND")]
  pub backend: Option<String>,

  #[command(flatten)]
  pub passthrough: NixPassthroughArgs,

  /// Extra arguments passed to nix
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

#[derive(Debug, Args)]
/// Inspect or evaluate flake lib outputs
///
/// Lists all attributes under the flake's `lib` output recursively.
/// Use --eval to deeply evaluate them and catch errors.
pub struct LibArgs {
  /// Flake reference (defaults to current directory)
  pub flake_ref: Option<String>,

  /// Deeply evaluate all lib attrs (catches type errors, missing attrs,
  /// infinite recursion)
  #[arg(long, short = 'E')]
  pub eval: bool,

  /// Display tracebacks on errors
  #[arg(long, short = 't', env = "XI_SHOW_TRACE", value_parser = clap::builder::BoolishValueParser::new())]
  pub show_trace: bool,
}

/// Output format for `xi test`.
#[derive(Debug, Clone, Default, clap::ValueEnum)]
pub enum TestFormat {
  /// Colored human-readable output
  #[default]
  Pretty,
  /// Machine-readable JSON output
  Json,
}

/// Well-known test backends for `xi test`.
#[derive(Debug, Clone, clap::ValueEnum)]
pub enum TestBackend {
  /// Eval-time tests via `lib.runTests` (`{expected, expr}` pattern)
  RunTests,
  /// Build check derivations under `checks.<system>.*`
  Checks,
  /// Standalone nix-unit CLI
  NixUnit,
  /// Standalone nixt CLI
  Nixt,
  /// Snapshot testing with namaka
  Namaka,
}

#[derive(Debug, Args)]
/// Run Nix code tests across multiple backends
///
/// Auto-detects available test backends (runTests eval, checks build,
/// nix-unit, nixt, namaka) and runs them. Configure via .xi.toml [test].
pub struct TestArgs {
  /// Flake reference (defaults to current directory)
  pub flake_ref: Option<String>,

  /// Only run specific backends (can be repeated)
  #[arg(long, value_enum)]
  pub backend: Vec<TestBackend>,

  /// Filter test names (glob pattern)
  #[arg(long, short = 'F')]
  pub filter: Option<String>,

  /// Output format
  #[arg(long, value_enum, default_value_t)]
  pub format: TestFormat,

  /// List detected tests without running them
  #[arg(long, short = 'l')]
  pub list: bool,

  /// Interactive snapshot review mode (namaka only)
  #[arg(long)]
  pub review: bool,

  /// Watch for .nix file changes and re-run tests
  #[arg(long, short = 'w')]
  pub watch: bool,

  #[command(flatten)]
  pub passthrough: NixPassthroughArgs,

  /// Extra arguments passed to nix
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}
