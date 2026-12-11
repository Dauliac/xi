//! `xi vm start` / `stop` / `connect` / `status`: the `kind = "nixos"`
//! background-instance lifecycle, backed by [`crate::registry`].

use std::{
  os::unix::process::CommandExt as _,
  path::{Path, PathBuf},
  process::{Command, Stdio},
};

use color_eyre::Result;
use tracing::{info, warn};

use crate::{
  manifest::{Manifest, VmKind, VmManifestEntry},
  port,
  registry::{self, Instance, ResolvedAppPort},
  ssh_key,
};

/// Display mode for `xi vm start`, resolved from the manifest default and
/// an optional CLI override.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
  Graphical,
  Headless,
}

impl DisplayMode {
  /// Resolve the runner window mode. The flags only control the launch
  /// window; the build always comes from `entry.display`.
  ///
  /// # Errors
  ///
  /// Returns an error for `--graphical` on a headless-built entry: that
  /// guest has no display hardware, so a window is impossible.
  pub fn resolve(
    name: &str,
    entry: &VmManifestEntry,
    graphical_flag: bool,
    headless_flag: bool,
  ) -> Result<Self> {
    if headless_flag {
      if entry.display == crate::manifest::Display::Graphical {
        info!(
          "'{name}' is built graphical: --headless only hides the window \
           (-nographic); the guest still carries display hardware. Set \
           display = \"headless\" on xi.vm.{name} for the real win"
        );
      }
      return Ok(Self::Headless);
    }
    if graphical_flag && entry.display == crate::manifest::Display::Headless {
      color_eyre::eyre::bail!(
        "--graphical cannot open a window for '{name}': its build is \
         headless, so the guest has no display hardware. Set display = \
         \"graphical\" on the xi.vm.{name} entry and start it again"
      );
    }
    Ok(match entry.display {
      crate::manifest::Display::Graphical => Self::Graphical,
      crate::manifest::Display::Headless => Self::Headless,
    })
  }

  const fn as_str(self) -> &'static str {
    match self {
      Self::Graphical => "graphical",
      Self::Headless => "headless",
    }
  }
}

/// Find the `bin/run-*-vm` runner script nixpkgs' `qemu-vm.nix` places in
/// a `system.build.vm`/`vmWithBootLoader` output.
///
/// Its exact name depends on the backing configuration's `networking.hostName`
/// (`run-<hostname>-vm`), which this crate has no reason to duplicate, so
/// it is located by globbing `bin/` instead of recomputed.
///
/// # Errors
///
/// Returns an error if `bin/` has no `run-*-vm` entry.
pub fn find_runner_script(vm_store_path: &Path) -> Result<PathBuf> {
  let bin = vm_store_path.join("bin");
  let entries = std::fs::read_dir(&bin).map_err(|e| {
    color_eyre::eyre::eyre!("failed to read {}: {e}", bin.display())
  })?;
  for entry in entries.flatten() {
    let file_name = entry.file_name();
    let name = file_name.to_string_lossy();
    if name.starts_with("run-") && name.ends_with("-vm") {
      return Ok(entry.path());
    }
  }
  color_eyre::eyre::bail!(
    "no run-*-vm runner script found under {}",
    bin.display()
  )
}

/// Find the executable `nix-vm-test`'s `driverInteractive` output puts in
/// `bin/`.
///
/// Discovered rather than named, for the same reason
/// [`find_runner_script`] globs: the name belongs to the backend, not to
/// this crate. It is deliberately NOT hardcoded to `nixos-test-driver`
/// even though that is what the framework currently produces, because a
/// wrong hardcoded name would fail as "no such file" at exec time, after
/// a full distro image build, which is the most expensive place in this
/// flow to learn the name changed.
///
/// A single entry is taken whatever it is called. With several, one whose
/// name contains `driver` wins; the error lists what was actually there
/// so the next person does not have to go build the image to find out.
///
/// # Errors
///
/// Returns an error if `bin/` is unreadable, empty, or holds several
/// candidates with no `driver` among them.
pub fn find_driver_script(driver_store_path: &Path) -> Result<PathBuf> {
  let bin = driver_store_path.join("bin");
  let entries = std::fs::read_dir(&bin).map_err(|e| {
    color_eyre::eyre::eyre!("failed to read {}: {e}", bin.display())
  })?;
  let mut found: Vec<PathBuf> =
    entries.flatten().map(|entry| entry.path()).collect();
  found.sort();

  if let Some(driver) = found.iter().find(|path| {
    path
      .file_name()
      .is_some_and(|name| name.to_string_lossy().contains("driver"))
  }) {
    return Ok(driver.clone());
  }

  match found.as_slice() {
    [only] => Ok(only.clone()),
    [] => {
      color_eyre::eyre::bail!("no executable found under {}", bin.display())
    },
    several => {
      color_eyre::eyre::bail!(
        "cannot tell which of {} entries under {} is the interactive driver: \
         {}. None is named *driver*; name it explicitly here if the backend \
         changed.",
        several.len(),
        bin.display(),
        several
          .iter()
          .filter_map(|path| path.file_name())
          .map(|name| name.to_string_lossy().into_owned())
          .collect::<Vec<_>>()
          .join(", ")
      )
    },
  }
}

/// Resolve every port a `--background` (or foreground) start needs:
/// the implicit SSH forward plus every declared app forward.
///
/// # Errors
///
/// Returns an error if any port cannot be resolved (see
/// [`port::resolve_app_port`]).
pub fn resolve_ports(
  entry: &VmManifestEntry,
  allow_port_fallback: bool,
) -> Result<(u16, Vec<ResolvedAppPort>)> {
  let ssh_port = port::resolve_free_port(port::SSH_BASE_PORT)?;
  let mut app_ports = Vec::with_capacity(entry.ports.len());
  for forward in &entry.ports {
    let host_port = port::resolve_app_port(
      forward.host_port,
      allow_port_fallback,
      port::SSH_BASE_PORT.saturating_add(1000),
    )?;
    app_ports.push(ResolvedAppPort::from_forward(forward, host_port));
  }
  Ok((ssh_port, app_ports))
}

/// Build the `QEMU_NET_OPTS` hostfwd fragment for the resolved ports.
///
/// Matches nixpkgs' `qemu-vm.nix` runner script convention: a
/// comma-separated list of `hostfwd=<proto>::<host>-:<guest>` clauses,
/// appended to its own default `-netdev` by way of `QEMU_NET_OPTS`.
#[must_use]
pub fn qemu_net_opts(ssh_port: u16, app_ports: &[ResolvedAppPort]) -> String {
  let mut clauses = vec![format!("hostfwd=tcp::{ssh_port}-:22")];
  for app in app_ports {
    clauses.push(format!(
      "hostfwd={}::{}-:{}",
      app.protocol, app.host_port, app.guest_port
    ));
  }
  clauses.join(",")
}

/// `xi vm start <name>`: build the `--dev` artifact, then launch it.
///
/// Foreground: blocks for the VM's lifetime (`Command::exec`, replacing
/// this process, matching how `xi os build-vm --run` already launches a
/// VM). `--background`: spawns detached, registers the instance, and
/// returns once spawned.
///
/// # Errors
///
/// Returns an error if the VM is unknown, is `kind = "distro"` with
/// `--background` requested, if the build fails, or if the runner script
/// cannot be found or spawned.
#[expect(
  clippy::too_many_arguments,
  clippy::fn_params_excessive_bools,
  reason = "mirrors the CLI surface 1:1"
)]
pub fn start(
  flakeref: &str,
  manifest: &Manifest,
  state_dir: &Path,
  name: &str,
  graphical_flag: bool,
  headless_flag: bool,
  background: bool,
  allow_port_fallback: bool,
  with_bootloader: bool,
) -> Result<()> {
  let entry = manifest
    .get(name)
    .ok_or_else(|| color_eyre::eyre::eyre!("no VM named '{name}' in xi.vm"))?;

  // `&& background` is load-bearing. Without it this refused EVERY distro
  // start while telling the operator to "omit --background", which they
  // already had: the remedy named a change that does nothing. The verb
  // then had no distro path to fall through to either, so
  // `attrs::distro_interactive` sat written and unit-tested with zero
  // callers while `docs/guides/develop/vm.md` promised `start` ran it.
  if entry.kind != VmKind::Nixos && background {
    color_eyre::eyre::bail!(
      "'{name}' is kind = \"distro\": `start` runs its interactive driver in \
       the foreground (a QEMU window plus a Python console) and cannot \
       detach; omit --background to run it"
    );
  }

  if entry.kind == VmKind::Distro {
    // Flags that only mean something to a `system.build.vm`. Warned about
    // rather than ignored: a flag silently swallowed is how an operator
    // ends up believing it took effect (see bead xi-jgqh for the same
    // class of defect on `xi deploy`).
    if graphical_flag || headless_flag {
      warn!(
        "--graphical/--headless do not apply to kind = \"distro\": its \
         interactive driver owns the display"
      );
    }
    if with_bootloader {
      warn!("--with-bootloader does not apply to kind = \"distro\"");
    }
    return start_distro(flakeref, manifest, name);
  }

  let (_private_key, _public_key) = ssh_key::ensure_keypair(state_dir)?;

  let display =
    DisplayMode::resolve(name, entry, graphical_flag, headless_flag)?;
  let vm_path = crate::build::build_one(
    flakeref,
    manifest,
    name,
    crate::build::BuildVariant::Dev,
    with_bootloader,
  )?;
  let runner = find_runner_script(&vm_path)?;

  let (ssh_port, app_ports) = resolve_ports(entry, allow_port_fallback)?;
  let net_opts = qemu_net_opts(ssh_port, &app_ports);
  let qemu_opts = match display {
    DisplayMode::Headless => "-nographic".to_owned(),
    DisplayMode::Graphical => String::new(),
  };

  let display_label = display.as_str();
  info!("Starting '{name}' ({display_label}, ssh port {ssh_port})");

  let mut command = Command::new(&runner);
  command
    .env("QEMU_NET_OPTS", &net_opts)
    .env("QEMU_OPTS", &qemu_opts);

  if background {
    let control_path =
      registry::instance_dir(state_dir, name).join("control.sock");
    std::fs::create_dir_all(control_path.parent().unwrap_or(state_dir))
      .map_err(|e| {
        color_eyre::eyre::eyre!("failed to create state dir: {e}")
      })?;

    command
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null());
    // New session so the VM survives this process exiting; there is no
    // control-socket supervisor to keep it attached to (see
    // `registry`'s header comment).
    unsafe {
      command.pre_exec(|| {
        nix::unistd::setsid()
          .map(|_| ())
          .map_err(|e| std::io::Error::from_raw_os_error(e as i32))
      });
    }

    let child = command.spawn().map_err(|e| {
      color_eyre::eyre::eyre!("failed to spawn {}: {e}", runner.display())
    })?;

    registry::write(state_dir, name, &Instance {
      pid: child.id(),
      display: display.as_str().to_owned(),
      ssh_port,
      app_ports,
      control_path,
    })?;
    info!("'{name}' started in the background (pid {})", child.id());
    Ok(())
  } else {
    // Foreground: replace this process, matching `xi os build-vm --run`.
    let error = command.exec();
    Err(color_eyre::eyre::eyre!(
      "failed to exec {}: {error}",
      runner.display()
    ))
  }
}

/// `xi vm start <name>` for `kind = "distro"`: build the backend's
/// `driverInteractive` output and hand the terminal to it.
///
/// Foreground only, and not because of a missing feature: the driver is a
/// QEMU window plus an interactive Python console, so there is nothing to
/// detach to. `stop` and `connect` refuse this kind for the same reason -
/// there is no registered instance and no xi-managed SSH keypair, since
/// the guest is a vendor cloud image rather than a NixOS configuration
/// extended by `vm-guest.nix`.
///
/// Nothing is written to [`crate::registry`] on purpose: a registry entry
/// implies a pid `status` can probe and `stop` can signal, and a process
/// this function replaces itself with has neither.
///
/// # Errors
///
/// Returns an error if the VM is unknown, is not `kind = "distro"`, if the
/// driver build fails, or if its executable cannot be found or exec'd.
pub fn start_distro(
  flakeref: &str,
  manifest: &Manifest,
  name: &str,
) -> Result<()> {
  let entry = manifest
    .get(name)
    .ok_or_else(|| color_eyre::eyre::eyre!("no VM named '{name}' in xi.vm"))?;
  if entry.kind != VmKind::Distro {
    color_eyre::eyre::bail!("'{name}' is not kind = \"distro\"");
  }

  let attr = crate::attrs::distro_interactive(name);
  info!("Building {flakeref}#{attr}");
  let driver_path =
    crate::manifest::build_and_resolve_path(&format!("{flakeref}#{attr}"))?;
  let driver = find_driver_script(&driver_path)?;

  info!("Starting '{name}' (interactive driver)");
  let error = Command::new(&driver).exec();
  Err(color_eyre::eyre::eyre!(
    "failed to exec {}: {error}",
    driver.display()
  ))
}

/// `xi vm stop <name>`: terminate a backgrounded instance.
///
/// # Errors
///
/// Returns an error if no instance is registered, if the VM was not
/// started with `--background`, or if it is `kind = "distro"`.
pub fn stop(manifest: &Manifest, state_dir: &Path, name: &str) -> Result<()> {
  let entry = manifest
    .get(name)
    .ok_or_else(|| color_eyre::eyre::eyre!("no VM named '{name}' in xi.vm"))?;
  if entry.kind != VmKind::Nixos {
    color_eyre::eyre::bail!(
      "'{name}' is kind = \"distro\": stop is unsupported for this kind"
    );
  }

  let Some(instance) = registry::read(state_dir, name)? else {
    color_eyre::eyre::bail!(
      "'{name}' has no registered instance (not started with --background, or \
       already stopped)"
    );
  };

  registry::terminate(&instance)?;
  registry::clear(state_dir, name)?;
  info!("'{name}' stopped (was pid {})", instance.pid);
  Ok(())
}

/// One VM's `xi vm status` entry.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Status {
  pub name:      String,
  pub running:   bool,
  pub ssh_port:  Option<u16>,
  pub app_ports: Vec<ResolvedAppPort>,
}

/// `xi vm status [<name>|--all]`.
///
/// # Errors
///
/// Returns an error if `name` is given and unknown.
pub fn status(
  manifest: &Manifest,
  state_dir: &Path,
  name: &str,
) -> Result<Status> {
  if !manifest.contains_key(name) {
    color_eyre::eyre::bail!("no VM named '{name}' in xi.vm");
  }
  let instance = registry::read(state_dir, name)?;
  let running = instance.as_ref().is_some_and(registry::is_alive);
  Ok(Status {
    name: name.to_owned(),
    running,
    ssh_port: instance.as_ref().filter(|_| running).map(|i| i.ssh_port),
    app_ports: instance
      .filter(|_| running)
      .map(|i| i.app_ports)
      .unwrap_or_default(),
  })
}

/// `xi vm connect <name> [--console]`.
///
/// `--console` is not implemented by this PID-file-registry build (it
/// needs the control-socket `console-attach` RPC the design calls for;
/// see `registry`'s header comment) and returns a clear "not supported"
/// error rather than attempting and failing confusingly.
///
/// # Errors
///
/// Returns an error if the VM is unknown, is `kind = "distro"`, has no
/// running instance, or if `console` is requested.
pub fn connect(
  manifest: &Manifest,
  state_dir: &Path,
  name: &str,
  console: bool,
) -> Result<()> {
  let entry = manifest
    .get(name)
    .ok_or_else(|| color_eyre::eyre::eyre!("no VM named '{name}' in xi.vm"))?;
  if entry.kind != VmKind::Nixos {
    color_eyre::eyre::bail!(
      "'{name}' is kind = \"distro\": connect is unsupported - `start` \
       already opens an interactive console"
    );
  }
  if console {
    color_eyre::eyre::bail!(
      "--console is not implemented: it needs a control-socket supervisor \
       this build's PID-file registry does not provide"
    );
  }

  let Some(instance) = registry::read(state_dir, name)? else {
    color_eyre::eyre::bail!(
      "'{name}' has no running instance; run `xi vm start {name} \
       --background` first"
    );
  };
  if !registry::is_alive(&instance) {
    color_eyre::eyre::bail!(
      "'{name}' is registered but its process is gone; run `xi vm stop \
       {name}` to clear it"
    );
  }

  let (private_key, _public_key) = ssh_key::ensure_keypair(state_dir)?;

  let error = Command::new("ssh")
    .arg("-i")
    .arg(&private_key)
    .arg("-p")
    .arg(instance.ssh_port.to_string())
    .arg("-o")
    .arg("StrictHostKeyChecking=accept-new")
    .arg("-o")
    .arg("IdentitiesOnly=yes")
    .arg(format!("{}@127.0.0.1", entry.ssh_user))
    .exec();
  Err(color_eyre::eyre::eyre!("failed to exec ssh: {error}"))
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  fn entry(
    display: crate::manifest::Display,
    ports: Vec<crate::manifest::PortForward>,
  ) -> VmManifestEntry {
    VmManifestEntry {
      kind: VmKind::Nixos,
      display,
      with_bootloader: false,
      ssh_user: "xi".to_owned(),
      ports,
      distro: None,
      version: None,
    }
  }

  #[test]
  fn display_mode_headless_flag_hides_the_window_of_a_graphical_build() {
    let graphical_default = entry(crate::manifest::Display::Graphical, vec![]);
    assert_eq!(
      DisplayMode::resolve("demo", &graphical_default, false, true)
        .expect("--headless on a graphical build keeps working"),
      DisplayMode::Headless
    );
  }

  #[test]
  fn display_mode_refuses_graphical_flag_on_a_headless_build() {
    let headless_default = entry(crate::manifest::Display::Headless, vec![]);
    let error = DisplayMode::resolve("demo", &headless_default, true, false)
      .expect_err("a headless build has no display hardware to show");
    let message = error.to_string();
    assert!(
      message.contains("no display hardware")
        && message.contains("display = \"graphical\"")
        && message.contains("xi.vm.demo"),
      "error must name the manifest edit required, got: {message}"
    );
  }

  #[test]
  fn display_mode_falls_back_to_the_manifest_default() {
    let graphical_default = entry(crate::manifest::Display::Graphical, vec![]);
    assert_eq!(
      DisplayMode::resolve("demo", &graphical_default, false, false)
        .expect("no flags, manifest default applies"),
      DisplayMode::Graphical
    );
  }

  #[test]
  fn qemu_net_opts_always_includes_the_implicit_ssh_forward() {
    let opts = qemu_net_opts(22220, &[]);
    assert_eq!(opts, "hostfwd=tcp::22220-:22");
  }

  #[test]
  fn qemu_net_opts_appends_app_forwards() {
    let app_ports = vec![ResolvedAppPort {
      guest_port: 8080,
      host_port:  18080,
      protocol:   "tcp".to_owned(),
    }];
    let opts = qemu_net_opts(22220, &app_ports);
    assert_eq!(opts, "hostfwd=tcp::22220-:22,hostfwd=tcp::18080-:8080");
  }

  #[test]
  fn status_of_an_unknown_vm_is_an_error() {
    let manifest = Manifest::new();
    let dir = tempfile::tempdir().expect("tempdir");
    let err = status(&manifest, dir.path(), "nope").expect_err("must fail");
    assert!(err.to_string().contains("nope"));
  }

  #[test]
  fn status_of_a_never_started_vm_is_not_running() {
    let mut manifest = Manifest::new();
    manifest.insert(
      "gary".to_owned(),
      entry(crate::manifest::Display::Headless, vec![]),
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let result = status(&manifest, dir.path(), "gary").expect("status");
    assert!(!result.running);
    assert!(result.ssh_port.is_none());
  }

  #[test]
  fn stop_of_a_never_started_vm_is_an_error() {
    let mut manifest = Manifest::new();
    manifest.insert(
      "gary".to_owned(),
      entry(crate::manifest::Display::Headless, vec![]),
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let err = stop(&manifest, dir.path(), "gary").expect_err("must fail");
    assert!(err.to_string().contains("no registered instance"));
  }

  fn distro_manifest(name: &str) -> Manifest {
    let mut manifest = Manifest::new();
    manifest.insert(name.to_owned(), VmManifestEntry {
      kind:            VmKind::Distro,
      display:         crate::manifest::Display::Headless,
      with_bootloader: false,
      ssh_user:        "xi".to_owned(),
      ports:           vec![],
      distro:          Some("debian".to_owned()),
      version:         Some("13".to_owned()),
    });
    manifest
  }

  // The regression this bead exists for: the guard was missing
  // `&& background`, so it fired on a plain `xi vm start <distro>` and told
  // the operator to omit a flag they had never passed. Asserting on the
  // ABSENCE of that message, because the message was the symptom.
  #[test]
  fn starting_a_distro_vm_without_background_is_not_refused_for_background() {
    let manifest = distro_manifest("patrick");
    let dir = tempfile::tempdir().expect("tempdir");

    let err = start(
      ".",
      &manifest,
      dir.path(),
      "patrick",
      false,
      false,
      false,
      false,
      false,
    )
    .expect_err("no such flake attr here, so it cannot succeed");

    let message = err.to_string();
    assert!(
      !message.contains("--background"),
      "a start with no --background must not be refused for --background: \
       {message}"
    );
    // Pins the DISPATCH as well as the guard. Without this the test passes
    // even if the distro branch is deleted, because falling through to the
    // nixos path also fails without mentioning --background. The attr name
    // is the cheapest observable proof of which path ran.
    assert!(
      message.contains("distro-interactive"),
      "a distro start must reach the interactive driver, not the nixos \
       runner: {message}"
    );
  }

  // The other half: --background on a distro VM IS still refused, so the
  // fix did not trade one bug for a silent detach that cannot work.
  #[test]
  fn starting_a_distro_vm_with_background_is_still_refused() {
    let manifest = distro_manifest("patrick");
    let dir = tempfile::tempdir().expect("tempdir");

    let err = start(
      ".",
      &manifest,
      dir.path(),
      "patrick",
      false,
      false,
      true,
      false,
      false,
    )
    .expect_err("must fail");

    assert!(err.to_string().contains("--background"), "{err}");
  }

  #[test]
  fn start_distro_rejects_a_nixos_vm() {
    let mut manifest = Manifest::new();
    manifest.insert(
      "gary".to_owned(),
      entry(crate::manifest::Display::Headless, vec![]),
    );

    let err = start_distro(".", &manifest, "gary").expect_err("must fail");
    assert!(err.to_string().contains("not kind = \"distro\""), "{err}");
  }

  #[test]
  fn start_distro_rejects_an_unknown_vm() {
    let manifest = distro_manifest("patrick");
    let err = start_distro(".", &manifest, "nope").expect_err("must fail");
    assert!(err.to_string().contains("no VM named"), "{err}");
  }

  #[test]
  fn the_driver_script_is_discovered_whatever_it_is_called() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    std::fs::write(bin.join("some-unexpected-name"), b"").expect("write");

    let found = find_driver_script(dir.path()).expect("the sole entry wins");
    assert_eq!(found.file_name().expect("name"), "some-unexpected-name");
  }

  #[test]
  fn a_driver_named_entry_wins_over_its_siblings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    for name in ["aaa-helper", "nixos-test-driver", "zzz-helper"] {
      std::fs::write(bin.join(name), b"").expect("write");
    }

    let found = find_driver_script(dir.path()).expect("driver wins");
    assert_eq!(found.file_name().expect("name"), "nixos-test-driver");
  }

  // Ambiguity is an error naming what was there, rather than a guess: the
  // alternative is exec'ing the wrong binary after a full image build.
  #[test]
  fn several_non_driver_entries_are_an_error_that_lists_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    for name in ["alpha", "beta"] {
      std::fs::write(bin.join(name), b"").expect("write");
    }

    let err = find_driver_script(dir.path()).expect_err("must fail");
    let message = err.to_string();
    assert!(
      message.contains("alpha") && message.contains("beta"),
      "{message}"
    );
  }
}
