//! BDD: the `--override-input` configuration cascade reaches the
//! activation verbs, not just the flake verbs.
//!
//! `openspec/changes/xi-override-input-config/specs/
//! xi-override-input-config/spec.md` requires that a configured
//! `build.override_input` reaches nix on every command that accepts
//! flake arguments, and that each applied override is reported once per
//! invocation. `XiCommand::nix_command_shape`
//! (`crates/xi/src/interface.rs`) originally enumerated only the flake
//! verbs, so `xi deploy` / `xi os switch` / `xi home switch` /
//! `xi darwin switch` / `xi system switch` resolved nothing, installed
//! nothing, and printed no report - the exact commands a `.xi.local.toml`
//! pointing an input at a local checkout exists to serve.
//!
//! The assertions go through `effective_override_input()`, the single
//! function `generate_passthrough_args()` uses to emit the flag pairs, so
//! a pass here means nix really receives them.
//!
//! The configured value is a verbatim flakeref rather than a path on
//! purpose: path normalization has its own unit tests in
//! `crates/xi-core/src/override_input/tests.rs`, and what is under test
//! here is the plumbing from config to passthrough.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::collections::BTreeMap;

use clap::Parser;
use xi::{
  config::BuildConfig,
  interface::{Main, XiCommand},
  system::args::SystemSubcommand,
};

/// `nix-lib` is a real root input of this repository's own `flake.lock`,
/// which is what the cwd-relative flake discovery finds when the test
/// binary runs from `crates/xi/`. A name absent from that lock would be
/// dropped by the "scoped to the flake being operated on" gate and prove
/// nothing.
const INPUT: &str = "nix-lib";
const FLAKEREF: &str = "github:Dauliac/nix-lib/for-this-test";

/// A global config (`~/.config/xi/config.toml`) setting exactly one
/// override, the lowest rung of the cascade.
fn build_config() -> BuildConfig {
  BuildConfig {
    override_input: BTreeMap::from([(INPUT.to_string(), FLAKEREF.to_string())]),
    ..BuildConfig::default()
  }
}

/// Parse a real command line and run the cascade over it, exactly as
/// `xi::run` does after loading `config.toml`.
fn resolved_for(argv: &[&str]) -> XiCommand {
  let mut command =
    Main::try_parse_from(std::iter::once("xi").chain(argv.iter().copied()))
      .expect("the command line parses")
      .command;

  command.apply_override_input_config(&build_config());

  command
}

/// The override pairs the command would hand to nix.
fn emitted(command: &XiCommand) -> Vec<(String, String)> {
  match command {
    XiCommand::Deploy(args) => args.passthrough.effective_override_input(),
    XiCommand::Home(args) => {
      match &args.subcommand {
        xi_home::args::HomeSubcommand::Switch(a)
        | xi_home::args::HomeSubcommand::Build(a) => {
          a.common.passthrough.effective_override_input()
        },
        _ => Vec::new(),
      }
    },
    XiCommand::Os(args) => {
      match &args.subcommand {
        xi_nixos::args::OsSubcommand::Switch(a)
        | xi_nixos::args::OsSubcommand::Boot(a)
        | xi_nixos::args::OsSubcommand::Test(a) => {
          a.rebuild.common.passthrough.effective_override_input()
        },
        xi_nixos::args::OsSubcommand::Build(a) => {
          a.common.passthrough.effective_override_input()
        },
        _ => Vec::new(),
      }
    },
    XiCommand::System(args) => {
      match &args.subcommand {
        SystemSubcommand::Switch(a) | SystemSubcommand::Build(a) => {
          a.common.passthrough.effective_override_input()
        },
        _ => Vec::new(),
      }
    },
    _ => Vec::new(),
  }
}

/// Scenario: a configured override reaches `xi deploy`.
///
/// This is the reported case: `xi deploy` in a dotfiles checkout whose
/// `.xi.local.toml` points the `xi` input at a local working copy
/// printed `Building Home-Manager configuration` and nothing else,
/// because the cascade never ran for it.
#[test]
fn deploy_receives_the_configured_override() {
  let command = resolved_for(&["deploy"]);

  assert!(
    emitted(&command).contains(&(INPUT.to_string(), FLAKEREF.to_string())),
    "xi deploy must hand the configured override to nix, got {:?}",
    emitted(&command)
  );
}

/// Scenario: the same holds for the per-scope build verbs, which share
/// the passthrough `xi deploy` dispatches into.
///
/// The `switch` verbs themselves are no longer CLI-parseable
/// (xi-fxgx.5.4 removed them in favour of `xi deploy`; the enum variants
/// survive only for `deploy.rs`'s internal dispatch), so `build` is the
/// parseable half of the same shape.
#[test]
fn the_scope_build_verbs_receive_the_configured_override() {
  for argv in [vec!["home", "build"], vec!["os", "build"], vec![
    "system", "build",
  ]] {
    let command = resolved_for(&argv);

    assert!(
      emitted(&command).contains(&(INPUT.to_string(), FLAKEREF.to_string())),
      "xi {} must hand the configured override to nix, got {:?}",
      argv.join(" "),
      emitted(&command)
    );
  }
}

/// Scenario: a flag still wins per input name over the configured value,
/// on an activation verb exactly as on a flake verb.
#[test]
fn a_flag_outranks_the_configured_value_on_an_activation_verb() {
  let command = resolved_for(&[
    "deploy",
    "--override-input",
    INPUT,
    "github:Dauliac/nix-lib/from-the-flag",
  ]);

  let emitted = emitted(&command);

  assert!(
    emitted.contains(&(
      INPUT.to_string(),
      "github:Dauliac/nix-lib/from-the-flag".to_string()
    )),
    "the flag's value must win, got {emitted:?}"
  );
  assert!(
    !emitted.contains(&(INPUT.to_string(), FLAKEREF.to_string())),
    "the shadowed configured value must not also be emitted, got {emitted:?}"
  );
}

/// Scenario: a read-only subcommand of an activation verb installs
/// nothing.
///
/// `xi home status` only reads the sources state directory; it never
/// invokes nix. It carries no build passthrough, which is the gate -
/// without it the per-invocation report would advertise a substitution
/// that never happened.
#[test]
fn a_read_only_subcommand_installs_nothing() {
  let command = resolved_for(&["home", "status"]);

  assert!(
    matches!(
      &command,
      XiCommand::Home(args)
        if matches!(
          args.subcommand,
          xi_home::args::HomeSubcommand::Status(_)
        )
    ),
    "the fixture must still be `xi home status`"
  );
  assert!(
    emitted(&command).is_empty(),
    "a read-only subcommand must emit no override"
  );
}
