use std::str::FromStr;

use color_eyre::Result;
use xi_core::{
  command::{ElevationStrategy, ElevationStrategyArg},
  sink::{Sink, Stream},
};
use xi_view::Renderer as _;

pub mod bootstrap;
pub mod cache;
pub mod clean;
pub mod config;
pub mod deploy;
pub mod help;
pub mod interface;
pub mod live;
pub mod logging;
pub mod parse_error;
pub mod proxy;
pub mod sources;
pub mod system;

pub const XI_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const XI_REV: Option<&str> = option_env!("XI_REV");

/// Version string including commit rev when available (e.g. "4.4.0 (abc1234)").
pub fn long_version() -> &'static str {
  use std::sync::OnceLock;
  static VERSION: OnceLock<String> = OnceLock::new();
  VERSION.get_or_init(|| {
    XI_REV.map_or_else(
      || XI_VERSION.to_string(),
      |rev| format!("{XI_VERSION} ({rev})"),
    )
  })
}

/// Whether any argument on the command line names a known top-level
/// subcommand (by its primary name or an alias).
///
/// Used to tell a top-level `xi --help` from a subcommand one like `xi
/// build --help`: both fail `Main::try_parse()` with the same
/// `ErrorKind::DisplayHelp`, but only the former should get the
/// bounded-context-grouped help from `interface::grouped_help`.
fn has_known_subcommand_token() -> bool {
  use clap::CommandFactory;

  let cmd = crate::interface::Main::command();
  let known: std::collections::HashSet<&str> = cmd
    .get_subcommands()
    .flat_map(|sub| {
      std::iter::once(sub.get_name()).chain(sub.get_all_aliases())
    })
    .collect();
  std::env::args()
    .skip(1)
    .any(|arg| known.contains(arg.as_str()))
}

/// Render the full help of whichever command in the tree failed with a
/// missing-subcommand error, e.g. `xi cache` or `xi develop daemon`.
///
/// Every group command (`cache`, `clean`, `os`, `auth`, `develop daemon`,
/// ...) only holds a required subcommand field with no other args, so
/// there is nothing command-specific to special-case here: the failing
/// command's path comes straight from clap's own error context, and the
/// command itself is found by walking that path down the static command
/// tree built from [`crate::interface::Main`]. Returns `None` for a
/// top-level failure (bare `xi`) so the caller falls back to
/// [`crate::interface::grouped_help`].
fn missing_subcommand_help(err: &clap::Error) -> Option<String> {
  use clap::{
    CommandFactory,
    error::{ContextKind, ContextValue},
  };

  let path = err.context().find_map(|(kind, value)| {
    match (kind, value) {
      (ContextKind::InvalidSubcommand, ContextValue::String(path)) => {
        Some(path.as_str())
      },
      _ => None,
    }
  })?;

  let mut segments = path.split_whitespace().skip(1).peekable();
  segments.peek()?;

  let mut cmd = crate::interface::Main::command();
  // `Command::command()` only augments args/subcommands; it never runs
  // clap's internal build pass, so a subcommand cloned out of it below
  // has not yet inherited the parent's styles (propagation happens
  // during that pass, normally triggered lazily by `get_matches`).
  // Force it now, before cloning out the subcommand, or its help
  // renders with clap's default styling instead of `Main`'s.
  cmd.build();
  for name in segments {
    cmd = cmd.find_subcommand(name)?.clone();
  }
  // The cloned-out subcommand never went through the parent's build
  // pass that would otherwise set its bin_name to the full path, so
  // the usage line would show just "cache" instead of "xi cache". Use
  // the path clap's own error already resolved.
  cmd.set_bin_name(path);
  // The plain `Display`, not `StyledStr::ansi()`: task 14.2 took the ink
  // out of `xi_core::cli_help::styles()`, so `.ansi()` would only wrap
  // the same bytes in a reset sequence nothing asked for. Matches
  // `xi_core::cli_help::grouped_help`, which this falls back to.
  Some(cmd.render_long_help().to_string())
}

/// Run xi with arguments parsed from the process environment.
///
/// # Errors
///
/// Returns an error if logging setup, Nix environment validation, environment
/// checks, or the selected command fails.
pub fn main() -> Result<()> {
  // Handle dynamic shell completions before anything else.
  // When COMPLETE=<shell> is set, this outputs completion candidates and exits.
  clap_complete::CompleteEnv::with_factory(
    <crate::interface::Main as clap::CommandFactory>::command,
  )
  .complete();

  // ---------------------------------------------------------------------
  // The composition root.
  //
  // Task 15.3 of `openspec/changes/xi-output-design-system/tasks.md`:
  // "exactly one site constructs a renderer". This is that site, and
  // `crates/xi/tests/bdd_composition_root.rs` fails the build if a
  // second one appears. Every crate below this line receives the sink;
  // none of them may build one.
  //
  // Where the capability cascade goes: task 4.3, in `xi-design-semantic`, is
  // what will resolve the tier, the colour decision and the stream here, and
  // hand the result to the sink/renderer constructed on this line. It
  // does not exist yet, so nothing is faked in its place - the sink is
  // built unconditionally and the cascade will slot in above it.
  //
  // Why it sits this high rather than after logging and config load,
  // which is where the cascade itself will eventually want to be: the
  // two short-circuit exits below (`--help` at any depth, and a missing
  // subcommand) print through this same sink and then call
  // `std::process::exit`, long before logging is set up. One sink above
  // them is the only arrangement in which they and the dispatch share
  // it. A `Sink` holds no state, reads no environment and opens no
  // handle, so constructing it before argument parsing costs nothing and
  // commits to nothing; when the cascade lands it will need the parsed
  // global flags, and moving the *decision* below the parse while
  // leaving the help and parse-error paths with their own early
  // rendering is a trade 4.3 has to make explicitly rather than
  // inherit.
  let sink = Sink::stdio();

  let mut args = match <crate::interface::Main as clap::Parser>::try_parse() {
    Ok(args) => args,
    // `DisplayHelp` fires for ANY `--help`/`-h`, at any depth (e.g. `xi
    // build --help` too), with the subcommand's own help text already
    // rendered into `err`. Only override it when no subcommand token is
    // present at all, i.e. this is top-level `xi -h` / `xi --help` -
    // otherwise fall through to `err.exit()` so `xi build --help` keeps
    // showing build's help, not ours.
    Err(err)
      if err.kind() == clap::error::ErrorKind::DisplayHelp
        && !has_known_subcommand_token() =>
    {
      xi_core::cli_help::print_styled(&crate::interface::grouped_help(), &sink);
      std::process::exit(0)
    },
    // A subcommand's own `--help` / `-h`. clap already rendered its
    // flat 326-line version into `err`; task 2.5 replaces it with the
    // `help.usage` view, which leads with what the command is for, puts
    // worked examples above the flags, and - for `-h` - states how many
    // flag groups it held back rather than dropping them silently.
    // Falls through to clap when the path resolves to nothing this
    // owns.
    Err(err)
      if err.kind() == clap::error::ErrorKind::DisplayHelp
        && let Some(rendered) = crate::help::render(
          &std::env::args().skip(1).collect::<Vec<_>>(),
        ) =>
    {
      for line in rendered.lines() {
        sink.line(xi_core::sink::Stream::Out, line);
      }
      let _ = &err;
      std::process::exit(0)
    },
    // A required subcommand was missing, at ANY depth (`xi cache`, `xi
    // develop daemon`, ...). Rather than clap's terse one-liner + short
    // usage, print the full help of whichever command in the tree
    // actually failed - same DX as `-h` would give for that command.
    Err(err) if err.kind() == clap::error::ErrorKind::MissingSubcommand => {
      let help = missing_subcommand_help(&err)
        .unwrap_or_else(crate::interface::grouped_help);
      xi_core::cli_help::print_styled(&help, &sink);
      std::process::exit(err.exit_code())
    },
    // A parse error, drawn as `report.failure · usage`: the headline,
    // a frame spanning the offending argv token, the did-you-mean as a
    // remedy, and `xi help`. The exit code is clap's own, so a parse
    // error stays a parse error however it is drawn (task 2.6).
    // Anything this does not own - a missing required argument, a
    // conflict - keeps reaching clap's handling untouched.
    Err(err)
      if let Some(view) = crate::parse_error::view(
        &err,
        &std::env::args().skip(1).collect::<Vec<_>>(),
      ) =>
    {
      // Through `crate::live::renderer()` and not `Plain`, which is bead
      // xi-dqc4's finding: `Plain` is the conformance renderer, and a
      // mistyped command is read on a terminal the root has measured.
      //
      // Safe this early, even though the cascade has not landed, because
      // `renderer()` receives nothing and resolves everything itself
      // from the process: `isatty(stderr)`, `TERM`, `TERM_PROGRAM`,
      // `NO_COLOR`, `CLICOLOR_FORCE` (`live::read`) and the winsize
      // ioctl, all of it through `Capabilities::detect`, a pure function
      // of that `Environment` which takes no flag. No parsed flag is an
      // input, so the renderer returned before the parse is the one
      // returned after it. The two arms above already rely on exactly
      // this: `grouped_help` and `help::render` both call `renderer()`
      // from an `Err` arm of this same `try_parse`.
      //
      // Colour suppression travels by the `NO_COLOR` env var, which
      // `renderer()` reads off the process itself, so this path honours
      // it as every other site does. When 4.3 lands a parsed colour flag
      // it will have to reach all three pre-parse sites, not this one.
      for line in crate::live::renderer().render_to_string(&view).lines() {
        sink.line(xi_core::sink::Stream::Err, line);
      }
      std::process::exit(crate::parse_error::exit_code(&err))
    },
    Err(err) => err.exit(),
  };

  // Backward compatibility: support XI_ELEVATION_PROGRAM env var if
  // XI_ELEVATION_STRATEGY is not set.
  // TODO: Remove this fallback in a future version
  if args.elevation_strategy.is_none()
    && let Some(old_value) = std::env::var("XI_ELEVATION_PROGRAM")
      .ok()
      .filter(|v| !v.is_empty())
  {
    tracing::warn!(
      "XI_ELEVATION_PROGRAM is deprecated, use XI_ELEVATION_STRATEGY instead. \
       Falling back to XI_ELEVATION_PROGRAM for backward compatibility. \
       Accepted values: none, passwordless, program:<path>"
    );
    match ElevationStrategyArg::from_str(&old_value) {
      Ok(strategy) => args.elevation_strategy = Some(strategy),
      Err(e) => {
        tracing::warn!(
          "Failed to parse XI_ELEVATION_PROGRAM value '{}': {}. Falling back \
           to none.",
          old_value,
          e
        );
      },
    }
  }

  // `--config`/`XI_CONFIG` (clap's own `env = "XI_CONFIG"` already
  // populates `args.config` from either), re-exported into the
  // process environment so every reader that consults `XI_CONFIG`
  // directly rather than through `args.config` (`xi-flake`'s own
  // project-config cascade, `config::default_config_path`) sees a
  // CLI-only `--config` the same way it would see the env var,
  // including through a self-elevation re-exec, since `XI_CONFIG`
  // already survives that via the existing `XI_*` passthrough.
  //
  // Safety: called early, before any additional threads exist.
  if let Some(path) = &args.config {
    unsafe {
      std::env::set_var("XI_CONFIG", path);
    }
  }

  // Completions need no logging, nix, or config — short-circuit early
  if let crate::interface::XiCommand::Completions(ref comp_args) = args.command
  {
    comp_args.run();
    return Ok(());
  }

  // Set up logging
  crate::logging::setup_logging(args.verbosity, &sink)?;
  tracing::debug!("{args:#?}");
  tracing::debug!(%XI_VERSION, ?XI_REV);

  // Drain any pending notification from a previous async cache push,
  // through the one sink constructed above.
  if let Some(notification) = xi_core::cache::drain_notification() {
    sink.line(Stream::Err, notification);
  }

  // The installer pre-check has to run before `verify_nix_environment`,
  // which shells out to `nix --version` and would otherwise fail first
  // with "No output from nix --version command". On a machine that has
  // Nix this is a PATH lookup and nothing more.
  //
  // Both are skipped for a command that doesn't need `nix` at all (a
  // `sources`/`status` read): otherwise `sudo xi system status` fails
  // here before it ever gets to read anything, because `sudo` resets
  // `PATH` and drops the invoking user's `nix`.
  if args.command.needs_nix() {
    if let Some(scope) = args.command.sources_scope() {
      xi_core::sources::switch::ensure_nix_available_for(scope)?;
    }

    // Check Nix version upfront
    xi_core::checks::verify_nix_environment()?;
  }

  // Once we assert required Nix features, validate xi environment checks
  // For now, this is just XI_* variables being set. More checks may be
  // added to setup_environment in the future.
  xi_core::checks::verify_variables()?;

  // Load config.toml and apply cache defaults to command args
  match crate::config::ConfigStore::load_default() {
    Ok(store) => {
      match store.config() {
        Ok(config) => {
          tracing::debug!("Loaded config from {}", store.path().display());
          args.command.apply_cache_config(&config.cache);
          args.command.apply_build_config(&config.build);
          args.command.apply_override_input_config(&config.build);
          args.command.apply_cache_pull_config(&config.cache);
          args.command.apply_locate_config(&config.locate);
          args.command.apply_repl_config(&config.repl);
        },
        Err(e) => {
          tracing::warn!("Failed to parse config: {e}");
        },
      }
    },
    Err(e) => {
      // Not debug: reaching here means a rung exists and could not be
      // read or parsed, which silently costs the operator every
      // setting they wrote, cache targets included. A missing config
      // is not an error and never lands here.
      tracing::warn!("No config loaded: {e}");
    },
  }

  let elevation =
    args
      .elevation_strategy
      .as_ref()
      .map_or(ElevationStrategy::Auto, |arg| {
        match arg {
          ElevationStrategyArg::Auto => ElevationStrategy::Auto,
          ElevationStrategyArg::None => ElevationStrategy::None,
          ElevationStrategyArg::Passwordless => ElevationStrategy::Passwordless,
          ElevationStrategyArg::Program(path) => {
            ElevationStrategy::Prefer(path.clone())
          },
        }
      });

  args.command.run(elevation, &sink)
}
