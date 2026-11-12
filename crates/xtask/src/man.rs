use std::path::Path;

use clap::CommandFactory;
use roff::{Roff, bold, roman};

pub fn generate(out_dir: &str) -> Result<(), String> {
  let gen_dir = Path::new(out_dir);
  if !gen_dir.exists() {
    std::fs::create_dir_all(gen_dir).map_err(|e| {
      format!("Failed to create output directory '{out_dir}': {e}")
    })?;
  }

  let man_path = gen_dir.join("xi.1");
  let mut buffer: Vec<u8> = Vec::new();

  let mut cmd = xi::interface::Main::command();
  let mut man = clap_mangen::Man::new(cmd.clone());
  man = man.manual("xi manual".to_string());
  man
    .render_title(&mut buffer)
    .map_err(|e| format!("Failed to render title: {e}"))?;
  man
    .render_name_section(&mut buffer)
    .map_err(|e| format!("Failed to render name section: {e}"))?;
  man
    .render_synopsis_section(&mut buffer)
    .map_err(|e| format!("Failed to render synopsis section: {e}"))?;
  man
    .render_description_section(&mut buffer)
    .map_err(|e| format!("Failed to render description section: {e}"))?;
  render_command_recursive(&mut cmd, 1, &mut buffer)?;

  // EXIT STATUS section
  let statuses = [
    ("0", "Successful program execution."),
    ("1", "Unsuccessful program execution."),
    ("101", "The program panicked."),
  ];
  let mut sect = Roff::new();
  sect.control("SH", ["EXIT STATUS"]);
  for (code, reason) in statuses {
    sect.control("IP", [code]).text([roman(reason)]);
  }
  sect
    .to_writer(&mut buffer)
    .map_err(|e| format!("Failed to write exit status section: {e}"))?;

  // ENVIRONMENT section
  let env_vars = [
    (
      "XI_NO_CHECKS",
      "When set (any non-empty value), skips startup checks such as Nix \
       version and experimental feature validation. Useful for generating \
       completions or running in constrained build environments.",
    ),
    (
      "XI_FLAKE",
      "Preferred path/reference to a directory containing your flake.nix used \
       by XIwhen running flake-based commands. Historically FLAKE was used; \
       XIwill migrate FLAKE into XI_FLAKE if present.",
    ),
    (
      "XI_OS_FLAKE",
      "Command-specific flake reference for xi os commands. Takes precedence \
       over XI_FLAKE.",
    ),
    (
      "XI_HOME_FLAKE",
      "Command-specific flake reference for xi home commands. Takes \
       precedence over XI_FLAKE.",
    ),
    (
      "XI_DARWIN_FLAKE",
      "Command-specific flake reference for xi darwin commands. Takes \
       precedence over XI_FLAKE.",
    ),
    (
      "XI_FILE",
      "Preferred path to a directory/file containing a Nix expression. Chosen \
       after os/home/darwin-specific env vars, but before XI_FLAKE.",
    ),
    (
      "XI_ATTRP",
      "Nix attribute path for an expression specified with XI_FILE. For \
       example, nixosConfigurations.<hostname>.",
    ),
    (
      "XI_SUDO_ASKPASS",
      "Path to a program used as SUDO_ASKPASS when XItself-elevates with sudo.",
    ),
    (
      "XI_PRESERVE_ENV",
      "Controls whether environment variables marked for preservation are \
       passed to elevated commands. Set to \"0\" to disable, \"1\" to force. \
       If unset, defaults to enabled.",
    ),
    (
      "XI_SHOW_ACTIVATION_LOGS",
      "Controls whether activation output is displayed. By default, \
       activation output is hidden. Setting to \"1\" shows full logs.",
    ),
    (
      "XI_LOG",
      "Sets the tracing/log filter for XI. Uses tracing_subscriber format \
       (e.g., xi=trace).",
    ),
    (
      "XI_NO_NOM",
      "Disable nix-output-monitor (nom) for build processes. Set to \"1\" or \
       \"true\" to disable nom. Equivalent of --no-nom. Can also be set via \
       config.toml [build] nom = false.",
    ),
    (
      "XI_MAX_JOBS",
      "Number of concurrent jobs Nix should run. Equivalent of --max-jobs / \
       -j. Can also be set via config.toml [build] max_jobs.",
    ),
    (
      "XI_KEEP_GOING",
      "Continue building despite encountering errors. Set to \"1\" or \
       \"true\". Equivalent of --keep-going / -k. Can also be set via \
       config.toml [build] keep_going = true.",
    ),
    (
      "XI_SHOW_TRACE",
      "Display tracebacks on errors. Set to \"1\" or \"true\". Equivalent of \
       --show-trace / -t. Can also be set via config.toml [build] show_trace \
       = true.",
    ),
    (
      "XI_IMPURE",
      "Allow impure builds. Set to \"1\" or \"true\". Equivalent of --impure. \
       Can also be set via config.toml [build] impure = true.",
    ),
    (
      "XI_ACCEPT_FLAKE_CONFIG",
      "Accept configuration from flakes. Set to \"1\" or \"true\". Equivalent \
       of --accept-flake-config. Can also be set via config.toml [build] \
       accept_flake_config = true.",
    ),
    (
      "XI_OFFLINE",
      "Build without internet access. Set to \"1\" or \"true\". Equivalent of \
       --offline. Can also be set via config.toml [build] offline = true.",
    ),
    (
      "XI_CONNECT_TIMEOUT",
      "Substituter connection timeout in seconds. Prevents long hangs when \
       binary caches are unreachable. Default: 5. Set to 0 to disable (use \
       nix's default of no timeout). Can also be set via config.toml [build] \
       connect_timeout = 5.",
    ),
    (
      "XI_DIFF",
      "Control package diff display: \"auto\", \"always\", or \"never\". \
       Equivalent of --diff.",
    ),
    (
      "XI_REMOTE_CLEANUP",
      "Whether to clean up remote processes on interrupt via pkill. Opt-in \
       due to fragile behavior.",
    ),
    (
      "XI_SSHOPTS",
      "SSH options for remote operations. Takes precedence over NIX_SSHOPTS. \
       Accepts the same format as NIX_SSHOPTS.",
    ),
    (
      "XI_SUDOOPTS",
      "Extra arguments inserted into the sudo invocation when XIelevates \
       privileges. Takes precedence over NIX_SUDOOPTS.",
    ),
    (
      "NIXOS_INSTALL_BOOTLOADER",
      "Forwarded to switch-to-configuration. If true, forces bootloader \
       installation. Also available via --install-bootloader.",
    ),
    (
      "NIXOS_NO_CHECK",
      "Forwarded to switch-to-configuration during activation. Inhibits \
       certain NixOS service checks.",
    ),
    (
      "NIX_SSHOPTS",
      "SSH options passed to Nix commands for remote builds. XI_SSHOPTS takes \
       precedence when both are set.",
    ),
    (
      "NIX_SUDOOPTS",
      "Extra arguments inserted into the sudo invocation. Supported for \
       nixos-rebuild compatibility; XI_SUDOOPTS takes precedence.",
    ),
    (
      "NIX_CONFIG",
      "Nix configuration options passed to all Nix commands.",
    ),
    (
      "NIX_REMOTE",
      "Remote store configuration for Nix operations.",
    ),
    (
      "NIX_SSL_CERT_FILE",
      "SSL certificate file for Nix HTTPS operations.",
    ),
    ("NIX_USER_CONF_FILES", "User configuration files for Nix."),
  ];
  let mut sect = Roff::new();
  sect.control("SH", ["ENVIRONMENT"]);
  for (var, desc) in env_vars {
    sect.control("IP", [var]).text([roman(desc)]);
  }
  sect
    .to_writer(&mut buffer)
    .map_err(|e| format!("Failed to write environment section: {e}"))?;

  // FILES section
  let files = [
    (
      "/nix/var/nix/profiles/system",
      "System profile directory containing system generations.",
    ),
    (
      "/run/current-system",
      "Symlink to the currently active system profile.",
    ),
    (
      "/etc/specialisation",
      "NixOS specialisation detection. Contains the active specialisation \
       name.",
    ),
  ];
  let mut sect = Roff::new();
  sect.control("SH", ["FILES"]);
  for (path, desc) in files {
    sect.control("IP", [path]).text([roman(desc)]);
  }
  sect
    .to_writer(&mut buffer)
    .map_err(|e| format!("Failed to write files section: {e}"))?;

  // EXAMPLES section
  //
  // `xi deploy` replaced the four `<scope> switch` verbs, so no example
  // here may spell one: they no longer parse. Only flags `DeployArgs`
  // actually declares may appear on a `xi deploy` line - it is a
  // hand-assembled union, not a flatten of each scope's rebuild args,
  // so per-scope knobs like `--hostname`/`--specialisation` are *not*
  // part of it and belong on the surviving per-scope verbs instead.
  let examples = [
    (
      "Activate this host's configuration from its adopted sources",
      "xi deploy",
    ),
    (
      "Activate the flake in the current working directory",
      "xi deploy --local .",
    ),
    (
      "Print the resolved deployment plan without building anything",
      "xi deploy -n",
    ),
    ("Roll out to every discovered target", "xi deploy --fleet"),
    (
      "Roll out to one remote target, built on the target itself",
      "xi deploy web-01 --remote-build true",
    ),
    (
      "Activate only the user half of this host",
      "xi deploy --scope user",
    ),
    (
      "Build a NixOS configuration without activating it",
      "xi os build --hostname myhost --specialisation dev",
    ),
    (
      "Rollback to a previous NixOS generation",
      "xi os rollback --to 42",
    ),
    (
      "Build a home-manager configuration with backup",
      "xi home build --configuration alice@work --backup-extension .bak",
    ),
    ("Search for ripgrep", "xi search ripgrep"),
    (
      "Show supported platforms for a package",
      "xi search --platforms ripgrep",
    ),
    ("Clean all but keep 5 generations", "xi clean all --keep 5"),
    (
      "Clean a specific profile",
      "xi clean profile /nix/var/nix/profiles/system",
    ),
  ];
  let mut sect = Roff::new();
  sect.control("SH", ["EXAMPLES"]);
  for (desc, command) in examples {
    sect
      .control("TP", [])
      .text([roman(desc)])
      .text([bold(format!("$ {command}"))])
      .control("br", []);
  }
  sect
    .to_writer(&mut buffer)
    .map_err(|e| format!("Failed to write examples section: {e}"))?;

  std::fs::write(&man_path, buffer).map_err(|e| {
    format!("Failed to write manpage to '{}': {}", man_path.display(), e)
  })?;

  println!("Generated manpage to {out_dir}");
  Ok(())
}

fn render_command_recursive(
  cmd: &mut clap::Command,
  depth: usize,
  buffer: &mut Vec<u8>,
) -> Result<(), String> {
  let mut sect = Roff::new();

  // Section header
  let title = if depth == 1 { "OPTIONS" } else { "SUBCOMMAND" };
  sect.control("SH", [title]);

  // About/long_about/help
  if let Some(about) = cmd.get_long_about().or(cmd.get_about()) {
    sect.text([roman(about.to_string())]);
  }

  // Usage
  let usage = cmd.render_usage().to_string();
  sect.control("TP", []);
  sect.text([bold(usage)]);

  // Arguments/options
  for arg in cmd.get_arguments() {
    if arg.is_hide_set() {
      continue;
    }
    sect.control("TP", []);
    let mut opt = String::new();
    if let Some(short) = arg.get_short() {
      opt.push('-');
      opt.push(short);
      if arg.get_long().is_some() {
        opt.push_str(", ");
      }
    }
    if let Some(long) = arg.get_long() {
      opt.push_str("--");
      opt.push_str(long);
    }
    if !opt.is_empty() {
      sect.text([bold(opt)]);
    }
    if let Some(help) = arg.get_long_help().or(arg.get_help()) {
      sect.text([roman(help.to_string())]);
    }
    if let Some(env) = arg.get_env() {
      sect.text([roman(format!(" [env: {}]", env.to_string_lossy()))]);
    }
    let mut defaults_iter = arg.get_default_values().iter();
    if let Some(default) = defaults_iter.next() {
      sect.text([roman(format!(" [default: {}]", default.to_string_lossy()))]);
    }
    if arg.is_required_set() {
      sect.text([roman(" [required]")]);
    }
  }

  sect
    .to_writer(buffer)
    .map_err(|e| format!("Failed to render command section: {e}"))?;

  // Subcommands
  for sub in cmd.get_subcommands_mut() {
    render_command_recursive(sub, depth + 1, buffer)?;
  }

  Ok(())
}
