//! The `xi-vm-manifest` JSON built by `modules/flake-parts/vm.nix`
//! (via `modules/shared/lib/vm.nix`'s `mkVmPackages`).
//!
//! Display/runtime metadata only - the heavy build/check derivations
//! themselves are resolved by [`crate::attrs`]'s naming convention and
//! fetched directly by [`crate::build`], not through this file.

use std::{collections::BTreeMap, path::PathBuf};

use color_eyre::{Result, eyre::bail};
use nix_command::{CommandKind, NixCommand};
use serde::Deserialize;

use crate::attrs;

/// Which backend builds and runs a declared VM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VmKind {
  Nixos,
  Distro,
}

/// Default display mode for `xi vm start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Display {
  Graphical,
  Headless,
}

/// One declared app port forward.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortForward {
  pub guest_port: u16,
  pub host_port:  Option<u16>,
  pub protocol:   String,
}

/// One `xi.vm.<name>` entry's display/runtime metadata.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VmManifestEntry {
  pub kind:            VmKind,
  pub display:         Display,
  pub with_bootloader: bool,
  pub ssh_user:        String,
  pub ports:           Vec<PortForward>,
  pub distro:          Option<String>,
  pub version:         Option<String>,
}

/// Every declared VM, keyed by name.
pub type Manifest = BTreeMap<String, VmManifestEntry>;

/// Parse a manifest JSON document already read from disk.
///
/// Split from [`fetch`] so manifest-shape tests don't need a working
/// `nix` binary.
///
/// # Errors
///
/// Returns an error if `raw` is not a valid manifest document.
pub fn parse(raw: &str) -> Result<Manifest> {
  serde_json::from_str(raw)
    .map_err(|e| color_eyre::eyre::eyre!("invalid xi-vm-manifest.json: {e}"))
}

/// Whether `stderr` is nix reporting that the flake has no such
/// attribute, rather than a build that genuinely failed.
///
/// "Absence is an empty result, not a failure": a flake that declares
/// no VMs has no `xi-vm-manifest` output, and nix reports that the only
/// way it can, as an evaluation error. Telling the two apart is what
/// lets `xi vm list` answer "none declared" and exit 0 instead of
/// exiting 1 with nix's error naming an internal output.
///
/// This matches on nix's prose, which is a bridge and not a
/// destination: section 3's `xi-nixlog` owns the structured model of
/// what nix says, and when it lands this becomes a match on an event
/// rather than on a sentence. The attribute name is required to appear
/// as well as the phrase, so an unrelated missing attribute in a
/// transitive evaluation cannot be mistaken for "no VMs declared".
#[must_use]
pub fn reports_attribute_absent(stderr: &str, attribute: &str) -> bool {
  // Same *line*, not merely the same stream. Nix prints the phrase and
  // the attribute paths it tried on one line. Searching the whole
  // stderr for the two independently reports "no VMs declared" for a
  // flake that is actually broken: a different attribute goes missing
  // and a `while evaluating xi-vm-manifest` trace line elsewhere
  // supplies the second half of the match.
  stderr.lines().any(|line| {
    line.contains("does not provide attribute") && line.contains(attribute)
  })
}

/// The manifest, or `None` when this flake declares no VMs at all.
///
/// # Errors
///
/// Returns an error when the manifest exists but could not be built or
/// parsed. A flake that simply declares no VMs is `Ok(None)`.
pub fn fetch_declared(flakeref: &str) -> Result<Option<Manifest>> {
  let installable = format!("{flakeref}#{}", attrs::MANIFEST);

  let build = NixCommand::new(CommandKind::Build)
    .print_build_logs(false)
    .arg(&installable)
    .arg("--no-link")
    .arg("--print-out-paths");

  let output = build
    .output()
    .map_err(|e| color_eyre::eyre::eyre!("failed to run nix build: {e}"))?;
  let stderr = String::from_utf8_lossy(&output.stderr);

  if !output.status.success() {
    if reports_attribute_absent(&stderr, attrs::MANIFEST) {
      return Ok(None);
    }
    // A real failure. Nix's own output is the useful part, and it is
    // not repeated inside a second error box.
    bail!("nix build {installable} failed:\n{}", stderr.trim_end());
  }

  let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
  if path.is_empty() {
    bail!("nix build {installable} produced no output path");
  }
  let raw = std::fs::read_to_string(&path)
    .map_err(|e| color_eyre::eyre::eyre!("failed to read {path}: {e}"))?;
  parse(&raw).map(Some)
}

/// Build `installable` and return its realised store path.
///
/// Mirrors `xi-flake`'s `locate::build_and_resolve_path`: build once
/// (so build failures surface with full logs), then query
/// `--print-out-paths` (instant - the derivation is already cached).
///
/// # Errors
///
/// Returns an error if the build fails or produces no output path.
pub fn build_and_resolve_path(installable: &str) -> Result<PathBuf> {
  let build = NixCommand::new(CommandKind::Build)
    .print_build_logs(false)
    .arg(installable)
    .arg("--no-link");

  // `run_inherited`: this function takes only an installable and has no
  // `Sink`, and its doc says the point of building here is that "build
  // failures surface with full logs" - which inheriting the terminal does.
  // Threading a `Sink` in is follow-up work.
  let status = build
    .run_inherited()
    .map_err(|e| color_eyre::eyre::eyre!("failed to run nix build: {e}"))?;
  if !status.success() {
    bail!("nix build {installable} failed");
  }

  let query = NixCommand::new(CommandKind::Build)
    .print_build_logs(false)
    .arg(installable)
    .arg("--no-link")
    .arg("--print-out-paths");

  let output = query.output().map_err(|e| {
    color_eyre::eyre::eyre!("failed to resolve store path: {e}")
  })?;
  if !output.status.success() {
    bail!(
      "nix build --print-out-paths failed:\n{}",
      String::from_utf8_lossy(&output.stderr)
    );
  }

  let stdout = String::from_utf8_lossy(&output.stdout);
  let store_path = stdout
    .lines()
    .next()
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .ok_or_else(|| color_eyre::eyre::eyre!("nix build produced no output"))?;

  Ok(PathBuf::from(store_path))
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  #[test]
  fn parses_a_nixos_entry_with_an_app_port() {
    let raw = r#"{
      "gary": {
        "kind": "nixos",
        "display": "graphical",
        "withBootloader": false,
        "sshUser": "xi",
        "ports": [{"guestPort": 8080, "hostPort": 8080, "protocol": "tcp"}],
        "distro": null,
        "version": null
      }
    }"#;
    let manifest = parse(raw).expect("parse");
    let gary = manifest.get("gary").expect("gary entry");
    assert_eq!(gary.kind, VmKind::Nixos);
    assert_eq!(gary.display, Display::Graphical);
    assert!(!gary.with_bootloader);
    assert_eq!(gary.ssh_user, "xi");
    assert_eq!(gary.ports.len(), 1);
    assert_eq!(gary.ports[0].guest_port, 8080);
    assert_eq!(gary.ports[0].host_port, Some(8080));
  }

  #[test]
  fn parses_a_distro_entry_with_no_ports() {
    let raw = r#"{
      "patrick": {
        "kind": "distro",
        "display": "headless",
        "withBootloader": false,
        "sshUser": "xi",
        "ports": [],
        "distro": "debian",
        "version": "13"
      }
    }"#;
    let manifest = parse(raw).expect("parse");
    let patrick = manifest.get("patrick").expect("patrick entry");
    assert_eq!(patrick.kind, VmKind::Distro);
    assert_eq!(patrick.distro, Some("debian".to_owned()));
    assert_eq!(patrick.version, Some("13".to_owned()));
    assert!(patrick.ports.is_empty());
  }

  #[test]
  fn an_empty_manifest_parses_to_an_empty_map() {
    let manifest = parse("{}").expect("parse");
    assert!(manifest.is_empty());
  }

  #[test]
  fn malformed_json_is_a_clear_error() {
    let err = parse("not json").expect_err("must fail");
    assert!(err.to_string().contains("xi-vm-manifest.json"));
  }
}
