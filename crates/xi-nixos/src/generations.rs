use std::{
  collections::HashMap,
  fs,
  path::{Path, PathBuf},
  process,
};

use chrono::{DateTime, Utc};
use clap::ValueEnum;
use color_eyre::eyre::Result;
use tracing::debug;
use xi_core::command::{CommandKind, NixCommand};

#[derive(Debug, Clone)]
pub struct GenerationInfo {
  /// Number of a generation
  pub number: u64,

  /// Date on switch a generation was built
  pub date: String,

  /// `NixOS` version derived from `nixos-version`
  pub nixos_version: String,

  /// Version of the bootable kernel for a given generation
  pub kernel_version: String,

  /// Revision for a configuration. This will be the value
  /// set in `config.system.configurationRevision`
  pub configuration_revision: Option<String>,

  /// Specialisations, if any.
  pub specialisations: Option<Vec<String>>,

  /// Whether a given generation is the current one.
  pub current: bool,

  /// Closure size of the generation.
  pub closure_size: String,
}

#[derive(ValueEnum, Clone, Debug)]
pub enum Field {
  /// Generation Id
  Id,

  /// Build Date
  Date,

  /// Nixos Version
  Never,

  /// Kernel Version
  Kernel,

  /// Configuration Revision
  #[clap(name = "confRev")]
  Confrev,

  /// Specialisations
  Spec,

  /// Closure Size
  Size,
}

#[must_use]
pub fn from_dir(generation_dir: &Path) -> Option<u64> {
  generation_dir
    .file_name()
    .and_then(|os_str| os_str.to_str())
    .and_then(|generation_base| {
      let no_link_gen = generation_base.trim_end_matches("-link");
      no_link_gen
        .rsplit_once('-')
        .and_then(|(_, generation_num)| generation_num.parse::<u64>().ok())
    })
}

fn closure_size_from_json(
  json: &serde_json::Value,
  store_path_str: &str,
) -> Option<u64> {
  json.as_array().map_or_else(
    || {
      json.as_object().and_then(|obj| {
        obj
          .get(store_path_str)
          .and_then(|value| value.get("closureSize"))
          .and_then(serde_json::Value::as_u64)
      })
    },
    |arr| {
      arr.iter().find_map(|entry| {
        let path = entry.get("path")?.as_str()?;
        let size = entry.get("closureSize")?.as_u64()?;
        (path == store_path_str).then_some(size)
      })
    },
  )
}

#[expect(clippy::cast_precision_loss)]
fn bytes_to_gb_string(bytes: u64) -> String {
  format!("{:.1} GB", bytes as f64 / 1_073_741_824.0)
}

/// Get closure sizes for all given generation directories in a single
/// `nix path-info` invocation.
///
/// # Returns
///
/// A map from generation directory path to formatted closure size
/// string.
#[must_use]
pub fn get_closure_sizes_batch(
  generation_dirs: &[&Path],
) -> HashMap<PathBuf, String> {
  if generation_dirs.is_empty() {
    return HashMap::new();
  }

  let store_paths: Vec<PathBuf> = generation_dirs
    .iter()
    .map(|p| p.read_link().unwrap_or_else(|_| p.to_path_buf()))
    .collect();

  let output = match NixCommand::new(CommandKind::PathInfo)
    .args(["-Sh", "--json"])
    .args(generation_dirs)
    .to_std_command()
    .output()
  {
    Ok(out) => out,
    Err(e) => {
      debug!("get_closure_sizes_batch: failed to run nix path-info: {e:?}");
      return HashMap::new();
    },
  };

  let output_str = String::from_utf8_lossy(&output.stdout);

  let json: serde_json::Value =
    match serde_json::from_str::<serde_json::Value>(&output_str) {
      Ok(j) => j,
      Err(e) => {
        debug!(
          "get_closure_sizes_batch: failed to parse JSON: {e} output: \
           {output_str}"
        );
        return HashMap::new();
      },
    };

  generation_dirs
    .iter()
    .zip(store_paths.iter())
    .map(|(gen_dir, store_path)| {
      let store_path_str = store_path.to_string_lossy();
      let size_str = closure_size_from_json(&json, &store_path_str)
        .map_or_else(|| "Unknown".to_string(), bytes_to_gb_string);
      (gen_dir.to_path_buf(), size_str)
    })
    .collect()
}

#[must_use]
pub fn get_closure_size(generation_dir: &Path) -> String {
  let store_path = generation_dir
    .read_link()
    .unwrap_or_else(|_| generation_dir.to_path_buf());
  let store_path_str = store_path.to_string_lossy();

  let output = match NixCommand::new(CommandKind::PathInfo)
    .args(["-Sh", "--json"])
    .arg(generation_dir)
    .to_std_command()
    .output()
  {
    Ok(out) => out,
    Err(e) => {
      debug!("get_closure_size: failed to run nix path-info: {e:?}");
      return "Unknown".to_string();
    },
  };

  let output_str = String::from_utf8_lossy(&output.stdout);

  let json: serde_json::Value =
    match serde_json::from_str::<serde_json::Value>(&output_str) {
      Ok(j) => j,
      Err(e) => {
        debug!(
          "get_closure_size: failed to parse JSON: {e} output: {output_str}"
        );
        return "Unknown".to_string();
      },
    };

  closure_size_from_json(&json, &store_path_str).map_or_else(
    || {
      debug!(
        "get_closure_size: store_path not found or closureSize missing. \
         store_path: {store_path_str}, output: {output_str}"
      );
      "Unknown".to_string()
    },
    bytes_to_gb_string,
  )
}

#[must_use]
pub fn describe(
  generation_dir: &Path,
  closure_size: Option<String>,
) -> Option<GenerationInfo> {
  let generation_number = from_dir(generation_dir)?;
  let closure_size =
    closure_size.unwrap_or_else(|| get_closure_size(generation_dir));
  // Get metadata once and reuse for both date and existence checks
  let metadata = fs::metadata(generation_dir).ok()?;
  let build_date = metadata
    .created()
    .or_else(|_| metadata.modified())
    .map_or_else(
      |_| "Unknown".to_string(),
      |system_time| {
        let duration = system_time
          .duration_since(std::time::UNIX_EPOCH)
          .unwrap_or_default();
        DateTime::<Utc>::from(std::time::UNIX_EPOCH + duration).to_rfc3339()
      },
    );

  let nixos_version = fs::read_to_string(generation_dir.join("nixos-version"))
    .unwrap_or_else(|_| "Unknown".to_string());

  // XXX: Nixpkgs appears to have changed where kernel modules are stored in a
  // recent change. I do not care to track which, but we should try the new path
  // and fall back to the old one IF and ONLY IF the new one fails. This is to
  // avoid breakage for outdated channels.
  let kernel_modules_dir_new =
    generation_dir.join("kernel-modules/lib/modules");
  let kernel_modules_dir_old = generation_dir
    .join("kernel")
    .canonicalize()
    .ok()
    .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
    .unwrap_or_else(|| generation_dir.to_path_buf())
    .join("lib/modules");

  let kernel_version = if kernel_modules_dir_new.exists() {
    fs::read_dir(&kernel_modules_dir_new).map_or_else(
      |_| "Unknown".to_string(),
      |entries| {
        let mut versions = Vec::with_capacity(4);
        for entry in entries.filter_map(Result::ok) {
          if let Some(name) = entry.file_name().to_str() {
            versions.push(name.to_string());
          }
        }
        versions.join(", ")
      },
    )
  } else if kernel_modules_dir_old.exists() {
    fs::read_dir(&kernel_modules_dir_old).map_or_else(
      |_| "Unknown".to_string(),
      |entries| {
        let mut versions = Vec::with_capacity(4);
        for entry in entries.filter_map(Result::ok) {
          if let Some(name) = entry.file_name().to_str() {
            versions.push(name.to_string());
          }
        }
        versions.join(", ")
      },
    )
  } else {
    "Unknown".to_string()
  };

  let configuration_revision = {
    let nixos_version_path = generation_dir.join("sw/bin/nixos-version");
    if nixos_version_path.exists() {
      process::Command::new(&nixos_version_path)
        .arg("--configuration-revision")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    } else {
      None
    }
  };

  let specialisations = {
    let specialisation_path = generation_dir.join("specialisation");
    if specialisation_path.exists() {
      let specs = fs::read_dir(specialisation_path)
        .map(|entries| {
          entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect::<Vec<String>>()
        })
        .unwrap_or_default();
      if specs.is_empty() { None } else { Some(specs) }
    } else {
      None
    }
  };

  // Check if this generation is the current one
  let Some(run_current_target) = fs::read_link("/run/current-system")
    .ok()
    .and_then(|p| fs::canonicalize(p).ok())
  else {
    return Some(GenerationInfo {
      number: generation_number,
      date: build_date,
      nixos_version,
      kernel_version,
      configuration_revision,
      specialisations,
      current: false,
      closure_size,
    });
  };

  let Some(gen_store_path) = fs::read_link(generation_dir)
    .ok()
    .and_then(|p| fs::canonicalize(p).ok())
  else {
    return Some(GenerationInfo {
      number: generation_number,
      date: build_date,
      nixos_version,
      kernel_version,
      configuration_revision,
      specialisations,
      current: false,
      closure_size,
    });
  };

  let current = run_current_target == gen_store_path;

  Some(GenerationInfo {
    number: generation_number,
    date: build_date,
    nixos_version,
    kernel_version,
    configuration_revision,
    specialisations,
    current,
    closure_size,
  })
}
