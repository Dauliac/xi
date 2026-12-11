use clap::Args;
use color_eyre::{Result, eyre::bail};
use nix_command::{CommandKind, NixCommand};
use tracing::{info, warn};

use crate::installable::Installable;

#[derive(Debug, Args)]
pub struct UpdateArgs {
  #[arg(short = 'u', long = "update", conflicts_with = "update_input")]
  /// Update all flake inputs
  pub update_all: bool,

  #[arg(short = 'U', long = "update-input", conflicts_with = "update_all")]
  /// Update the specified flake input(s)
  pub update_input: Option<Vec<String>>,
}

/// Update flake inputs for an installable.
///
/// # Errors
///
/// Returns an error if `nix flake update` fails.
pub fn update(
  installable: &Installable,
  inputs: Option<Vec<String>>,
  commit_lock_file: bool,
) -> Result<()> {
  let Installable::Flake { reference, .. } = installable else {
    warn!(
      "Only flake installables can be updated, {} is not supported",
      installable.str_kind()
    );
    return Ok(());
  };

  let mut cmd = NixCommand::new(CommandKind::Flake)
    .interactive(true)
    .arg("update");

  if commit_lock_file {
    cmd = cmd.arg("--commit-lock-file");
  }

  let message = match inputs {
    Some(inputs) if !inputs.is_empty() => {
      cmd = cmd.args(&inputs);

      let maybe_plural = if inputs.len() > 1 { "s" } else { "" };
      format!("Updating flake input{maybe_plural} {}", inputs.join(", "))
    },
    _ => "Updating all flake inputs".to_string(),
  };

  info!("{message}");

  // `run_inherited`, not `run_with_logs`: this command is built with
  // `.interactive(true)` above, so `run_with_logs` only ever
  // short-circuited to the inherited path from here and there were never
  // any bytes for it to relay. `nix flake update` owns the terminal while
  // it resolves inputs. The byte stream is unchanged.
  let status = cmd.arg("--flake").arg(reference).run_inherited()?;

  if !status.success() {
    bail!("{message} ({status})");
  }

  Ok(())
}
