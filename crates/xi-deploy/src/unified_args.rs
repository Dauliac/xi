//! The flag surface for the unified `xi deploy` verb.
//!
//! Per `xi-deploy-unified-verb/spec.md`'s "Every auto-detected decision
//! has a forcing flag" requirement, [`DeployArgs`] is the union of every
//! flag `switch` (via [`SwitchSourcesArgs`] and the loose, non-installable
//! pieces of [`CommonRebuildArgs`]) and `push` (via [`PushArgs`]) already
//! have, plus the flags only `xi deploy` needs: `--scope`, `--mechanism`,
//! `--local`/`--here`, `--target`, `--fleet`, and `--dry`/`-n`.
//!
//! [`CommonRebuildArgs`] is not flattened wholesale: it carries
//! [`InstallableArgs`](xi_core::installable::InstallableArgs)'s own
//! single-value positional, which would collide with the trailing, multi-value
//! positional this verb needs for its target-or-installable
//! disambiguation (`xi-deploy-unified-verb/spec.md`'s positional
//! requirement - a bare word is checked against the target set before
//! falling back to `classify_positional`, and two or more positionals
//! are always a target list). `--dry`/`-n` and `--force-dirty` are
//! likewise defined once each, even though both appear in more than one
//! of the unioned structs, so clap never sees the same flag declared
//! twice.
//!
//! This module only defines the flag surface and proves it parses; the
//! positional-disambiguation rule, the decision tree, and dispatch into
//! `switch`/`push` are owned by this change's other task groups.

use std::path::PathBuf;

use clap::Args;
use xi_core::{
  args::{CacheArgs, DiffType, NixBuildPassthroughArgs},
  sources::switch::SwitchSourcesArgs,
};

use crate::push::args::{
  BuildStrategy,
  CopyVia,
  PushBackend,
  PushMode,
  SourcesTransport,
};

/// Which half of the machine - or both - `xi deploy` governs.
///
/// A superset of `push`'s own `PushScope`: `All` has no equivalent there,
/// since `push` is always scoped to exactly one half.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum DeployScope {
  /// Host-wide configuration.
  #[default]
  System,
  /// Per-user configuration.
  User,
  /// Both, in sequence.
  All,
}

/// Which activation mechanism `xi deploy` should target, overriding
/// `SystemDeploymentKind::detect()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum DeployMechanism {
  /// `nixos-rebuild`, via `os switch`'s code path.
  Nixos,
  /// `darwin-rebuild`, via `darwin switch`'s code path.
  Darwin,
  /// `system-manager`, via `system switch`'s code path.
  SystemManager,
}

/// The worked examples `xi deploy --help` prints below its flag list.
///
/// A flag list answers "what can I pass"; it never answers "which three
/// flags do I combine for the thing I actually want". These are the
/// cases the flag headings ("Where", "How it builds", "Safety") cut
/// across: local vs. remote, one host vs. a fleet, preview vs. real,
/// build-here vs. build-there, and build-without-activating - which
/// `deploy` deliberately cannot do at all, so the last block points at
/// the per-scope `build` verbs that can.
///
/// Attached as `after_long_help` rather than `after_help` so `-h` stays
/// a one-screen flag summary; the short help gets the pointer line in
/// [`DEPLOY_EXAMPLES_HINT`] instead.
const DEPLOY_EXAMPLES: &str = "\
Examples:
  Activate this host from its adopted sources - the no-flag default,
  which resolves local-vs-fleet from host state:
    $ xi deploy

  Force a local activation, whatever a configured fleet would imply:
    $ xi deploy --local

  Build and activate the flake in the current working dir:
    $ xi deploy --local .
    $ xi deploy --local . --force-dirty         # tree has uncommitted edits
    $ xi deploy --local . --force-working-dir   # path disagrees with config

  Deploy only the user half, or both halves in sequence:
    $ xi deploy --scope user
    $ xi deploy --scope all

  Adopt a config repo on a machine that has none yet, then activate it:
    $ xi deploy --adopt --branch main git@github.com:you/dotfiles.git

  Deploy one remote machine, by inventory or flake-discovered name:
    $ xi deploy web-01
    $ xi deploy --target web-01     # when the name could read as a path

  Deploy several named machines - two or more positionals are always
  read as a target list, never as an installable:
    $ xi deploy web-01 web-02

  Deploy the whole discovered fleet, or a tag/regex slice of it:
    $ xi deploy --fleet
    $ xi deploy --fleet --on @prod

  Print the resolved plan and stop - builds nothing, ships nothing,
  activates nothing:
    $ xi deploy -n
    $ xi deploy --fleet --on @prod -n

  Build here and copy the closure in (the default), or have the target
  build from synced sources itself:
    $ xi deploy web-01
    $ xi deploy web-01 --remote-build true

  Build every target upfront and stop before shipping, then ship that
  manifest later without rebuilding anything:
    $ xi deploy --fleet --build-strategy batched --build-only
    $ xi deploy --fleet --from-manifest <state dir>/push-manifest.json

  Guard a risky rollout: confirm first, roll a target back when the new
  generation is not confirmed within 60s, stop at the first failure:
    $ xi deploy --fleet --ask --magic-rollback 60 --fail-fast

  To build a configuration without activating it, `deploy` is the wrong
  verb - it always activates what it builds. Use the per-scope build
  verbs, which also own repl/rollback/generation inspection:
    $ xi os build        # NixOS            (also: boot, test, rollback, info)
    $ xi darwin build    # nix-darwin
    $ xi system build    # system-manager
    $ xi home build      # home-manager
";

/// The one-line pointer `-h` prints in place of [`DEPLOY_EXAMPLES`].
const DEPLOY_EXAMPLES_HINT: &str =
  "Run `xi deploy --help` for worked examples.";

/// The full flag surface for `xi deploy`.
///
/// See the module docs for why this is a hand-assembled union rather
/// than a flatten of `SwitchSourcesArgs`, `CommonRebuildArgs`, and
/// `PushArgs` in one shot.
///
/// `--help` groups the surface into three headings: "Where"
/// (target/scope/mechanism resolution, including `sources`'s
/// `--branch`/`--adopt`/`--no-adopt` and their `--force`/`--force-dirty`
/// overrides - all five answer "which source, at which location"), "How
/// it builds" (backend, build strategy, and the Nix-level build knobs),
/// and "Safety" (confirmation, preview, rollback, and failure handling).
/// Every plain flag carries an explicit `help_heading` rather than
/// leaning on clap's `next_help_heading` stickiness: `clap_derive`
/// rejects `#[command(next_help_heading = ...)]` on a plain `#[arg]`
/// field, accepting it only on `flatten`/`subcommand` fields, so a
/// flattened sub-struct's own un-annotated fields (`sources`,
/// `passthrough`, `cache`) pick up their heading from
/// `next_help_heading` set on the flatten field itself instead.
#[derive(Debug, Clone, Args)]
#[command(
  after_help = DEPLOY_EXAMPLES_HINT,
  after_long_help = DEPLOY_EXAMPLES,
)]
pub struct DeployArgs {
  /// A fleet target name, a path/URL/scp-spec installable to adopt or
  /// build, or several target names (two or more positionals are
  /// always read as a target list).
  #[arg(trailing_var_arg = true, help_heading = "Where")]
  pub targets: Vec<String>,

  /// Force every positional to be read as a fleet target name.
  #[arg(long, help_heading = "Where")]
  pub target: Vec<String>,

  /// Which half of the machine to deploy.
  #[arg(long, value_enum, help_heading = "Where")]
  pub scope: Option<DeployScope>,

  /// Force a specific activation mechanism, bypassing host detection.
  #[arg(long, value_enum, help_heading = "Where")]
  pub mechanism: Option<DeployMechanism>,

  /// Activate locally, bypassing the fleet-rollout branch of the
  /// decision tree.
  #[arg(long, alias = "here", help_heading = "Where")]
  pub local: bool,

  /// Force a whole-fleet rollout, bypassing the local-activation
  /// branches of the decision tree.
  #[arg(long, help_heading = "Where")]
  pub fleet: bool,

  /// Filter discovered targets by tag (`@tag`) or by regex.
  #[arg(long, help_heading = "Where")]
  pub on: Option<String>,

  /// Flags shared with every scope's `switch`: `--branch`, `--adopt`,
  /// `--no-adopt`, `--force`, `--force-dirty`.
  #[command(flatten, next_help_heading = "Where")]
  pub sources: SwitchSourcesArgs,

  /// Whether to display a package diff.
  #[arg(long, short, value_enum, default_value_t = DiffType::Auto, env = "XI_DIFF", help_heading = "How it builds")]
  pub diff: DiffType,

  /// Path to save the result link, defaults to using a temporary directory.
  #[arg(long, short, help_heading = "How it builds")]
  pub out_link: Option<PathBuf>,

  /// Show activation logs.
  ///
  /// Every scope swallows the activation script's own stdout/stderr by
  /// default (home-manager and nix-darwin's activation scripts in
  /// particular can be chatty); without this, a failure surfaces only
  /// as "Activation failed" with an exit status and no detail. Carried
  /// through unchanged to whichever scope's own `SystemRebuildArgs`/
  /// `OsRebuildActivateArgs`/etc. this resolves to - each already had
  /// this flag before `xi deploy` unified them.
  #[arg(long, env = "XI_SHOW_ACTIVATION_LOGS", value_parser = clap::builder::BoolishValueParser::new(), help_heading = "How it builds")]
  pub show_activation_logs: bool,

  #[command(flatten, next_help_heading = "How it builds")]
  pub passthrough: NixBuildPassthroughArgs,

  #[command(flatten, next_help_heading = "How it builds")]
  pub cache: CacheArgs,

  /// Force a specific deployment backend.
  #[arg(long, value_enum, default_value_t = PushBackend::Auto, help_heading = "How it builds")]
  pub backend: PushBackend,

  /// Bring-up phases to run, comma separated.
  #[arg(
    long,
    default_value = "activate",
    value_name = "CSV",
    help_heading = "How it builds"
  )]
  pub phase: String,

  /// Evaluate locally and copy a closure, or sync the sources dir.
  #[arg(long, value_enum, help_heading = "How it builds")]
  pub mode: Option<PushMode>,

  /// Build on the target instead of copying a closure in.
  #[arg(long, help_heading = "How it builds")]
  pub remote_build: Option<bool>,

  /// Order the target to pull its own sources, or have the operator copy them
  ///
  /// Left unset, the sources-transport ladder decides instead: a per-host
  /// `.xi.toml [[push.hosts]]` override, then the table-level `.xi.toml
  /// [push] sources-transport` default, then the compiled floor
  /// `operator-copy`. `target-pull` is only correct when the target's own
  /// `xi-sources-daemon` can reach the configured remote directly; an
  /// explicit `--mode` still outranks whatever this resolves to.
  #[arg(long, value_enum, help_heading = "How it builds")]
  pub sources_transport: Option<SourcesTransport>,

  /// Retry attempts for a transient SSH/rsync/`nix copy` failure
  ///
  /// Left unset, the retry-attempts ladder decides instead: `.xi.toml
  /// [push] retry-attempts` (a per-host `[[push.hosts]]` override first,
  /// then the table-level default), then the compiled floor of `3`.
  /// `--retry 0` disables retrying entirely (one attempt).
  #[arg(long, value_name = "N", help_heading = "How it builds")]
  pub retry: Option<u32>,

  /// Number of targets to activate concurrently.
  #[arg(
    long,
    default_value_t = 1,
    value_name = "N",
    help_heading = "How it builds"
  )]
  pub parallel: usize,

  /// Upload the closure from here, or let the target substitute it.
  #[arg(long, value_enum, default_value_t = CopyVia::Local, help_heading = "How it builds")]
  pub copy_via: CopyVia,

  /// Allocate a PTY so a remote sudo password prompt reaches the terminal.
  #[arg(long, help_heading = "How it builds")]
  pub interactive_sudo: bool,

  /// Build every target upfront, or interleave building with shipping
  #[arg(long, value_enum, default_value_t = BuildStrategy::Interleaved, help_heading = "How it builds")]
  pub build_strategy: BuildStrategy,

  /// Build every selected target upfront, write its manifest, and stop
  /// before shipping anything
  ///
  /// Only meaningful with `--build-strategy batched`: there is nothing to
  /// build upfront under the default interleaved strategy. The manifest
  /// is written into the push's state dir, where a later `--from-manifest`
  /// invocation reads it back.
  #[arg(long, help_heading = "How it builds")]
  pub build_only: bool,

  /// Ship a previously built manifest instead of building anything
  ///
  /// Skips `nix build` entirely: every target the manifest names is
  /// copied and activated from its recorded store path. Written by an
  /// earlier `--build-strategy batched --build-only` invocation.
  #[arg(long, value_name = "PATH", help_heading = "How it builds")]
  pub from_manifest: Option<PathBuf>,

  /// Only print the resolved plan, without building, copying, or
  /// activating anything.
  #[arg(long, short = 'n', alias = "dry-run", help_heading = "Safety")]
  pub dry: bool,

  /// Ask for confirmation.
  #[arg(long, short, help_heading = "Safety")]
  pub ask: bool,

  /// Seconds to confirm the new generation in before rolling back (0 = off).
  #[arg(
    long,
    default_value_t = 0,
    value_name = "SECONDS",
    help_heading = "Safety"
  )]
  pub magic_rollback: u64,

  /// Stop at the first failing target instead of finishing the rest.
  #[arg(long, help_heading = "Safety")]
  pub fail_fast: bool,

  /// Reattach to a remote-build push instead of starting a new one
  ///
  /// With no id, lists every local push receipt
  /// (`<state dir>/push-receipts/*.json`), newest first, probing each
  /// one's target for reachability. With an id, reattaches to that
  /// receipt's unit - not implemented yet (`xi-enwe.2.2`).
  #[arg(
    long,
    num_args = 0..=1,
    default_missing_value = "",
    value_name = "PUSH_ID",
    help_heading = "Safety"
  )]
  pub reattach: Option<String>,

  /// Run `command` exactly once, the first time a terminal outcome
  /// (success or failure) for this push's remote unit is observed and
  /// its local receipt is removed - by this process, or by a later
  /// `xi push --reattach`
  #[arg(long, value_name = "COMMAND", help_heading = "Safety")]
  pub notify: Option<String>,
}

impl xi_core::args::HasCacheArgs for DeployArgs {
  fn cache_args_mut(&mut self) -> Option<&mut CacheArgs> {
    Some(&mut self.cache)
  }
}

impl xi_core::args::HasBuildArgs for DeployArgs {
  fn build_passthrough_mut(&mut self) -> Option<&mut NixBuildPassthroughArgs> {
    Some(&mut self.passthrough)
  }
}

#[cfg(test)]
mod tests {
  use clap::Parser;

  use super::*;
  use crate::push::args::{
    BuildStrategy,
    CopyVia,
    PushBackend,
    PushMode,
    SourcesTransport,
  };

  #[derive(Debug, Parser)]
  struct TestCli {
    #[command(flatten)]
    args: DeployArgs,
  }

  fn parse(args: &[&str]) -> clap::error::Result<DeployArgs> {
    TestCli::try_parse_from(std::iter::once("xi").chain(args.iter().copied()))
      .map(|cli| cli.args)
  }

  #[test]
  fn no_flags_at_all_parses_with_every_default() {
    let args = parse(&[]).expect("parses");
    assert!(args.targets.is_empty());
    assert!(args.target.is_empty());
    assert!(args.scope.is_none());
    assert!(args.mechanism.is_none());
    assert!(!args.local);
    assert!(!args.fleet);
    assert!(!args.dry);
    assert!(!args.sources.adopt);
    assert!(!args.sources.no_adopt);
    assert!(!args.sources.force);
    assert!(!args.sources.force_dirty);
    assert_eq!(args.sources.branch, None);
    assert!(!args.ask);
    assert!(matches!(args.diff, DiffType::Auto));
    assert!(!args.show_activation_logs);
    assert_eq!(args.out_link, None);
    assert_eq!(args.on, None);
    assert!(matches!(args.backend, PushBackend::Auto));
    assert_eq!(args.phase, "activate");
    assert!(args.mode.is_none());
    assert_eq!(args.remote_build, None);
    assert!(args.sources_transport.is_none());
    assert_eq!(args.retry, None);
    assert!(matches!(args.build_strategy, BuildStrategy::Interleaved));
    assert!(!args.build_only);
    assert_eq!(args.from_manifest, None);
    assert_eq!(args.magic_rollback, 0);
    assert_eq!(args.parallel, 1);
    assert!(!args.interactive_sudo);
    assert!(matches!(args.copy_via, CopyVia::Local));
    assert!(!args.fail_fast);
    assert_eq!(args.reattach, None);
    assert_eq!(args.notify, None);
  }

  // SwitchSourcesArgs flags, unchanged.

  #[test]
  fn switch_sources_flags_parse_identically() {
    let args =
      parse(&["--branch", "main", "--adopt", "--force", "--force-dirty"])
        .expect("parses");
    assert_eq!(args.sources.branch, Some("main".to_owned()));
    assert!(args.sources.adopt);
    assert!(args.sources.force);
    assert!(args.sources.force_dirty);
  }

  #[test]
  fn flags_before_the_positional_still_parse_as_flags() {
    // `targets` is `trailing_var_arg = true`: a flag has to precede
    // the positional. A caller building this argv programmatically
    // (`xi deploy`'s own bootstrap-adopt, re-exec'ing itself under
    // sudo with an explicit `--adopt`/`--branch`) has to get this
    // order right, or the flag is silently swallowed into `targets`
    // instead of being parsed - see the next test.
    let args =
      parse(&["--adopt", "--branch", "master", "/some/path"]).expect("parses");
    assert_eq!(args.sources.branch, Some("master".to_owned()));
    assert!(args.sources.adopt);
    assert_eq!(args.targets, vec!["/some/path".to_owned()]);
  }

  #[test]
  fn a_flag_after_the_positional_is_swallowed_into_targets() {
    let args =
      parse(&["--adopt", "/some/path", "--branch", "master"]).expect("parses");
    assert_eq!(
      args.sources.branch, None,
      "trailing_var_arg ate --branch/master as targets, not a flag"
    );
    assert_eq!(args.targets, vec![
      "/some/path".to_owned(),
      "--branch".to_owned(),
      "master".to_owned()
    ]);
  }

  #[test]
  fn adopt_and_no_adopt_still_conflict() {
    let err = parse(&["--adopt", "--no-adopt"]).expect_err("conflict");
    assert_eq!(
      err.kind(),
      clap::error::ErrorKind::ArgumentConflict,
      "got: {err}"
    );
  }

  // CommonRebuildArgs's loose flags (minus the installable positional).

  #[test]
  fn dry_short_flag_and_long_alias_both_parse() {
    assert!(parse(&["-n"]).expect("parses").dry);
    assert!(parse(&["--dry-run"]).expect("parses").dry);
    assert!(parse(&["--dry"]).expect("parses").dry);
  }

  #[test]
  fn ask_diff_and_out_link_parse_identically() {
    let args = parse(&["-a", "--diff", "always", "--out-link", "/tmp/result"])
      .expect("parses");
    assert!(args.ask);
    assert!(matches!(args.diff, DiffType::Always));
    assert_eq!(args.out_link, Some(PathBuf::from("/tmp/result")));
  }

  /// The user-visible break of bead xi-1mo7: `--no-nom` no longer
  /// parses.
  ///
  /// Task 10.4 kept it accepted-and-ignored so no script would break on
  /// the release that still shipped nom. With the integration gone, a
  /// flag naming a feature xi does not have is worse than one that
  /// errors: it tells an operator the knob still does something. The
  /// error is the honest answer, and task 10.5's migration note says so
  /// in words.
  #[test]
  fn the_removed_no_nom_flag_is_rejected() {
    assert!(
      parse(&["--no-nom"]).is_err(),
      "--no-nom names a feature xi no longer has"
    );
  }

  #[test]
  fn show_activation_logs_parses_as_a_flag() {
    assert!(!parse(&[]).expect("parses").show_activation_logs);
    assert!(
      parse(&["--show-activation-logs"])
        .expect("parses")
        .show_activation_logs
    );
  }

  #[test]
  fn nix_build_passthrough_flags_still_parse() {
    let args = parse(&["-j", "4", "--keep-going", "-t"]).expect("parses");
    assert_eq!(args.passthrough.max_jobs, Some(4));
    assert!(args.passthrough.keep_going);
    assert!(args.passthrough.show_trace);
  }

  #[test]
  fn cache_flags_still_parse() {
    let args =
      parse(&["--push-to", "s3://cache", "--no-push"]).expect("parses");
    assert_eq!(args.cache.push_to, Some("s3://cache".to_owned()));
    assert!(args.cache.no_push);
  }

  // PushArgs flags, unchanged.

  #[test]
  fn push_flags_parse_identically() {
    let args = parse(&[
      "--on",
      "@web",
      "--backend",
      "colmena",
      "--phase",
      "activate",
      "--mode",
      "sources",
      "--remote-build",
      "true",
      "--magic-rollback",
      "30",
      "--parallel",
      "4",
      "--interactive-sudo",
      "--copy-via",
      "target",
      "--fail-fast",
    ])
    .expect("parses");
    assert_eq!(args.on, Some("@web".to_owned()));
    assert!(matches!(args.backend, PushBackend::Colmena));
    assert_eq!(args.phase, "activate");
    assert!(matches!(args.mode, Some(PushMode::Sources)));
    assert_eq!(args.remote_build, Some(true));
    assert_eq!(args.magic_rollback, 30);
    assert_eq!(args.parallel, 4);
    assert!(args.interactive_sudo);
    assert!(matches!(args.copy_via, CopyVia::Target));
    assert!(args.fail_fast);
  }

  // Task xi-6mf6.1.1: PushArgs flags re-exposed on `xi deploy`.

  #[test]
  fn sources_transport_parses_given_and_omitted() {
    assert!(parse(&[]).expect("parses").sources_transport.is_none());
    assert!(matches!(
      parse(&["--sources-transport", "target-pull"])
        .expect("parses")
        .sources_transport,
      Some(SourcesTransport::TargetPull)
    ));
  }

  #[test]
  fn retry_parses_given_and_omitted() {
    assert_eq!(parse(&[]).expect("parses").retry, None);
    assert_eq!(parse(&["--retry", "5"]).expect("parses").retry, Some(5));
  }

  #[test]
  fn build_strategy_parses_given_and_defaults_to_interleaved_when_omitted() {
    assert!(matches!(
      parse(&[]).expect("parses").build_strategy,
      BuildStrategy::Interleaved
    ));
    assert!(matches!(
      parse(&["--build-strategy", "batched"])
        .expect("parses")
        .build_strategy,
      BuildStrategy::Batched
    ));
  }

  #[test]
  fn build_only_parses_given_and_omitted() {
    assert!(!parse(&[]).expect("parses").build_only);
    assert!(parse(&["--build-only"]).expect("parses").build_only);
  }

  #[test]
  fn from_manifest_parses_given_and_omitted() {
    assert_eq!(parse(&[]).expect("parses").from_manifest, None);
    assert_eq!(
      parse(&["--from-manifest", "/tmp/push-manifest.json"])
        .expect("parses")
        .from_manifest,
      Some(PathBuf::from("/tmp/push-manifest.json"))
    );
  }

  // Task xi-6mf6.1.2: PushArgs's --reattach/--notify re-exposed on `xi deploy`.

  #[test]
  fn reattach_parses_with_no_value_with_a_value_and_when_omitted() {
    assert_eq!(parse(&[]).expect("parses").reattach, None);
    assert_eq!(
      parse(&["--reattach"]).expect("parses").reattach,
      Some(String::new())
    );
    assert_eq!(
      parse(&["--reattach", "push-123"]).expect("parses").reattach,
      Some("push-123".to_owned())
    );
  }

  #[test]
  fn notify_parses_given_and_omitted() {
    assert_eq!(parse(&[]).expect("parses").notify, None);
    assert_eq!(
      parse(&["--notify", "echo done"]).expect("parses").notify,
      Some("echo done".to_owned())
    );
  }

  // New flags this verb adds on top of the union.

  #[test]
  fn scope_accepts_all_three_values_including_the_new_all_variant() {
    assert!(matches!(
      parse(&["--scope", "system"]).expect("parses").scope,
      Some(DeployScope::System)
    ));
    assert!(matches!(
      parse(&["--scope", "user"]).expect("parses").scope,
      Some(DeployScope::User)
    ));
    assert!(matches!(
      parse(&["--scope", "all"]).expect("parses").scope,
      Some(DeployScope::All)
    ));
  }

  #[test]
  fn mechanism_accepts_the_three_backends() {
    assert!(matches!(
      parse(&["--mechanism", "nixos"]).expect("parses").mechanism,
      Some(DeployMechanism::Nixos)
    ));
    assert!(matches!(
      parse(&["--mechanism", "darwin"]).expect("parses").mechanism,
      Some(DeployMechanism::Darwin)
    ));
    assert!(matches!(
      parse(&["--mechanism", "system-manager"])
        .expect("parses")
        .mechanism,
      Some(DeployMechanism::SystemManager)
    ));
  }

  #[test]
  fn local_and_its_here_alias_both_parse() {
    assert!(parse(&["--local"]).expect("parses").local);
    assert!(parse(&["--here"]).expect("parses").local);
  }

  #[test]
  fn fleet_forces_a_whole_fleet_rollout_flag() {
    assert!(parse(&["--fleet"]).expect("parses").fleet);
  }

  #[test]
  fn explicit_target_collects_every_occurrence() {
    let args =
      parse(&["--target", "web1", "--target", "web2"]).expect("parses");
    assert_eq!(args.target, vec!["web1".to_owned(), "web2".to_owned()]);
  }

  // Positional handling: a single trailing bucket, not split between an
  // installable slot and a target-list slot.

  #[test]
  fn a_single_bare_positional_lands_in_targets() {
    let args = parse(&["web1"]).expect("parses");
    assert_eq!(args.targets, vec!["web1".to_owned()]);
  }

  #[test]
  fn two_or_more_positionals_all_land_in_targets() {
    let args = parse(&["web1", "web2", "web3"]).expect("parses");
    assert_eq!(args.targets, vec![
      "web1".to_owned(),
      "web2".to_owned(),
      "web3".to_owned()
    ]);
  }

  #[test]
  fn flags_and_positionals_parse_together() {
    let args =
      parse(&["--scope", "user", "--dry", "./dotfiles"]).expect("parses");
    assert!(matches!(args.scope, Some(DeployScope::User)));
    assert!(args.dry);
    assert_eq!(args.targets, vec!["./dotfiles".to_owned()]);
  }

  // Task 3.2: the flag surface renders under three distinct `--help`
  // headings instead of one undifferentiated `Options:` block.

  #[test]
  fn help_renders_where_how_it_builds_and_safety_as_distinct_sections() {
    use clap::CommandFactory;

    let help = TestCli::command().render_long_help().to_string();

    let where_pos = help.find("Where:").expect("Where heading present");
    let how_pos = help
      .find("How it builds:")
      .expect("How it builds heading present");
    let safety_pos = help.find("Safety:").expect("Safety heading present");
    assert!(
      where_pos < how_pos && how_pos < safety_pos,
      "expected headings in order Where, How it builds, Safety; got:\n{help}"
    );

    // Spot-check representative flags land under the heading they were
    // grouped into, rather than bleeding into a neighboring section.
    let where_section = &help[where_pos..how_pos];
    let how_section = &help[how_pos..safety_pos];
    let safety_section = &help[safety_pos..];

    for flag in ["--scope", "--mechanism", "--fleet", "--on", "--adopt"] {
      assert!(
        where_section.contains(flag),
        "expected {flag} under Where; got:\n{where_section}"
      );
    }
    for flag in ["--backend", "--mode", "--copy-via", "--parallel"] {
      assert!(
        how_section.contains(flag),
        "expected {flag} under How it builds; got:\n{how_section}"
      );
    }
    for flag in ["--dry", "--ask", "--magic-rollback", "--fail-fast"] {
      assert!(
        safety_section.contains(flag),
        "expected {flag} under Safety; got:\n{safety_section}"
      );
    }
  }
}
