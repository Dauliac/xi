use std::{fs, path::Path};

use color_eyre::Result;
use xi_core::sink::{Sink, Stream};
use xi_view::Renderer;

use crate::{dirs, ui};

/// Check if a flake is trusted.
pub fn is_trusted(flake_root: &Path) -> bool {
  let Ok(canonical) = fs::canonicalize(flake_root) else {
    return false;
  };
  let fid = dirs::flake_id(&canonical);
  dirs::trust_dir().join(&fid).exists()
}

/// Trust a flake for automatic devshell activation.
///
/// # Errors
///
/// Returns an error if the trust marker cannot be written.
pub fn trust_flake(
  flake_ref: &str,
  _target: &str,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let canonical = fs::canonicalize(flake_ref).map_err(|e| {
    color_eyre::eyre::eyre!("Cannot resolve flake path '{}': {}", flake_ref, e)
  })?;
  let fid = dirs::flake_id(&canonical);
  let trust_dir = dirs::trust_dir();
  fs::create_dir_all(&trust_dir)?;
  let trust_path = trust_dir.join(&fid);
  fs::write(&trust_path, "")?;

  ui::success(sink, renderer, format!("trusted {}", canonical.display()));

  // Only show shell setup instructions if the hook is not loaded.
  // Every activation script (bash/zsh/fish) exports __XI_BIN as one of
  // its first lines, so its presence means the hook is already sourced
  // in this shell. (The previous check was __XI_ORIG_PATH, which no
  // activation script has ever written  -  it always showed this message.)
  //
  // Stderr, like the status line above it: this is advice about the run,
  // and `xi develop activate` is the command whose *stdout* a shell
  // sources. Putting the advice there would be shell code the shell could
  // not parse.
  if std::env::var_os("__XI_BIN").is_none() {
    ui::info(
      sink,
      renderer,
      "to activate automatically, add to your shell config:",
    );
    for advice in [
      "    bash (~/.bashrc):  eval \"$(xi develop activate bash)\"",
      "    zsh (~/.zshrc):    eval \"$(xi develop activate zsh)\"",
      "    fish (~/.config/fish/config.fish):  xi develop activate fish | \
       source",
    ] {
      sink.line(Stream::Err, advice);
    }
  }

  Ok(())
}

/// Revoke trust for a flake.
///
/// # Errors
///
/// Returns an error if the trust marker cannot be removed.
pub fn untrust_flake(
  flake_ref: &str,
  _target: &str,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let canonical = fs::canonicalize(flake_ref).map_err(|e| {
    color_eyre::eyre::eyre!("Cannot resolve flake path '{}': {}", flake_ref, e)
  })?;
  let fid = dirs::flake_id(&canonical);
  let trust_path = dirs::trust_dir().join(&fid);
  match fs::remove_file(&trust_path) {
    Ok(()) => {
      ui::success(sink, renderer, format!("untrusted {}", canonical.display()));
    },
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
      ui::warn(
        sink,
        renderer,
        format!("already untrusted: {}", canonical.display()),
      );
    },
    Err(e) => return Err(e.into()),
  }

  Ok(())
}
