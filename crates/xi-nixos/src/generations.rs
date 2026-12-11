use std::{
  collections::HashMap,
  fs,
  path::{Path, PathBuf},
  process,
};

use chrono::{DateTime, Utc};
use clap::ValueEnum;
use color_eyre::eyre::Result;
use nix_command::{CommandKind, NixCommand};
use nix_facts::{ClosureSize, Question, StorePath};
use tracing::debug;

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

  /// Closure size of the generation, in bytes, where it is known.
  ///
  /// # Why bytes, and why optional
  ///
  /// It was a `String`, and the string was built here by
  /// `bytes_to_gb_string`: `{:.1} GB` over a division by 1024^3, which
  /// labelled a binary scaling with a decimal unit. That was one of
  /// three byte formatters in three consumer crates, spelling one
  /// quantity two ways, and a consumer is not allowed to pick either the
  /// rung or the ink. The scaling lives in `xi_view::ByteSize` now and
  /// the row that inks it is `at-size`, so what crosses from here is the
  /// measurement.
  ///
  /// `Option` rather than the string `"Unknown"`, which is what the
  /// absence used to be spelled as. A word in a size column is a value
  /// that looks like an answer; `None` is an absence a renderer can
  /// state WITH ITS REASON, which is what `xi os info` now does. See
  /// `info_view::facts`.
  pub closure_size: Option<u64>,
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

/// The arguments that ask `nix path-info` for a closure size.
///
/// Taken from the question rather than typed here, which is what makes
/// the decode below legal to reuse: an argv that asked for something
/// else would be fed to a decoder written for this one. `args()[0]` is
/// `path-info`, which [`CommandKind::PathInfo`] already names, so the
/// subcommand is dropped; the probe path is dropped BY VALUE rather than
/// by position, so a question that one day puts its subject somewhere
/// other than last does not silently leave it in the argv for every
/// caller.
///
/// `-Sh` used to be typed here instead, and the `-h` is what this
/// deletes: `-h` asks nix to scale and label the number, and
/// `crates/nix-facts/src/closure_size.rs` records why that cannot stand,
/// "the `-h` there is human-readable formatting, and formatting a number
/// is not a fact". It also made the field a pre-formatted string, which
/// is how a consumer came to own a rung.
///
/// Whether this should be `Facts::get` per path instead of one
/// subprocess for many is NOT settled here: `design.md` section 7 of
/// `openspec/changes/xi-package-verbs` leaves the batch-versus-memo
/// trade to task 4.3, and this keeps the batch while taking the decode.
fn closure_size_flags(probe: &StorePath) -> Vec<String> {
  let invocation = ClosureSize::of(probe.clone()).ask();
  invocation
    .args()
    .iter()
    .skip(1)
    .filter(|arg| arg.as_str() != probe.as_str())
    .cloned()
    .collect()
}

/// The store path a generation link points at.
///
/// A generation directory is a symlink into the store, and the closure
/// size is a fact about its target. `StorePath::parse` is what refuses a
/// link that does not resolve into the store, which is the same refusal
/// the fact store performs before it will key one.
fn store_path_of(generation_dir: &Path) -> Option<StorePath> {
  let target = generation_dir
    .read_link()
    .unwrap_or_else(|_| generation_dir.to_path_buf());
  StorePath::parse(&target)
    .inspect_err(|why| {
      debug!("{} is not a store path: {why}", target.display());
    })
    .ok()
}

/// How big `path`'s closure is, read out of an answer about any number
/// of paths.
///
/// One decode, `nix_facts::ClosureSize`'s, and this function exists only
/// to name where it is called from. There used to be a second copy here,
/// `closure_size_from_json`, which handled the same two shapes nix
/// answers in - `CppNix` keys an object by store path, Lix returns an
/// array of records that name their own subject - and two copies of one
/// grammar drift silently: a size this crate read and the fact store
/// refused, or the reverse.
fn closure_size_of(path: &StorePath, answer: &[u8]) -> Option<u64> {
  ClosureSize::of(path.clone())
    .decode(answer)
    .inspect_err(|why| debug!("no closure size for {}: {why:?}", path.as_str()))
    .ok()
}

/// Get closure sizes for all given generation directories in a single
/// `nix path-info` invocation.
///
/// # Returns
///
/// A map from generation directory path to closure size in bytes. A
/// directory whose size could not be read is ABSENT from the map rather
/// than carrying a zero or a word: a size nobody could measure and a
/// closure of nothing are different answers, and only one of them is
/// true.
#[must_use]
pub fn get_closure_sizes_batch(
  generation_dirs: &[&Path],
) -> HashMap<PathBuf, u64> {
  let resolved: Vec<(&Path, StorePath)> = generation_dirs
    .iter()
    .filter_map(|dir| store_path_of(dir).map(|path| (*dir, path)))
    .collect();
  let Some((_, probe)) = resolved.first() else {
    return HashMap::new();
  };

  let output = match NixCommand::new(CommandKind::PathInfo)
    .args(closure_size_flags(probe))
    .args(resolved.iter().map(|(_, path)| path.as_str()))
    .to_std_command()
    .output()
  {
    Ok(out) => out,
    Err(e) => {
      debug!("get_closure_sizes_batch: failed to run nix path-info: {e:?}");
      return HashMap::new();
    },
  };

  resolved
    .iter()
    .filter_map(|(dir, path)| {
      closure_size_of(path, &output.stdout)
        .map(|bytes| ((*dir).to_path_buf(), bytes))
    })
    .collect()
}

/// How big one generation's closure is, in bytes, where that can be
/// measured.
#[must_use]
pub fn get_closure_size(generation_dir: &Path) -> Option<u64> {
  let path = store_path_of(generation_dir)?;

  let output = match NixCommand::new(CommandKind::PathInfo)
    .args(closure_size_flags(&path))
    .arg(path.as_str())
    .to_std_command()
    .output()
  {
    Ok(out) => out,
    Err(e) => {
      debug!("get_closure_size: failed to run nix path-info: {e:?}");
      return None;
    },
  };

  closure_size_of(&path, &output.stdout)
}

#[must_use]
pub fn describe(
  generation_dir: &Path,
  closure_size: Option<u64>,
) -> Option<GenerationInfo> {
  let generation_number = from_dir(generation_dir)?;
  // `or_else` and not `unwrap_or_else`: a caller that batched the sizes
  // and found none for this path has already asked, so asking again one
  // path at a time would spend a subprocess to learn the same nothing.
  // What distinguishes the two callers is whether they batched, not
  // whether the answer exists.
  let closure_size = closure_size.or_else(|| get_closure_size(generation_dir));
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

#[cfg(test)]
mod tests {
  use super::*;

  /// A store path shaped the way `StorePath::parse` insists on.
  ///
  /// Thirty-two base-32 characters and a name, which is the grammar
  /// `nix-facts` refuses anything else against. Spelled here rather than
  /// read from a store, so the test needs no Nix.
  const PATH: &str = "/nix/store/00000000000000000000000000000000-system-25.05";

  /// Scenario: the flags are the question's, minus the subcommand and
  /// the subject.
  ///
  /// GIVEN the argv `nix_facts::ClosureSize` asks with
  /// WHEN the generation module derives the flags it passes for many
  /// paths
  /// THEN what is left is the flags, with neither `path-info` nor the
  /// probe path among them
  ///
  /// The point is not the list. The point is that the list is NOT typed
  /// in this file: a batch call that asked for something other than what
  /// `ClosureSize::decode` reads would decode an answer to a different
  /// question, and the `-Sh` this replaced was exactly that drift with
  /// the `-h` making the number unreadable as a fact.
  #[test]
  fn the_batch_flags_are_the_questions_flags() {
    let path = StorePath::parse(PATH).expect("the grammar is satisfied");
    let flags = closure_size_flags(&path);

    assert!(
      !flags.iter().any(|arg| arg == "path-info"),
      "the subcommand is `CommandKind::PathInfo`'s to name, and passing it \
       again would make the argv `nix path-info path-info`: {flags:?}"
    );
    assert!(
      !flags.iter().any(|arg| arg == PATH),
      "the probe path survived into the shared flags, so every batch call \
       would ask about it as well as about its own paths: {flags:?}"
    );
    assert!(
      flags.iter().any(|arg| arg == "--closure-size"),
      "the flags do not ask for a closure size, so whatever they ask for \
       would be decoded as one: {flags:?}"
    );
    assert!(
      !flags.iter().any(|arg| arg.contains("-Sh") || arg == "-h"),
      "a human-readable flag is back in the argv. `-h` asks nix to scale and \
       label the number, and a formatted number is not a fact: {flags:?}"
    );
  }

  /// Scenario: a generation link that does not resolve into the store
  /// yields no question.
  ///
  /// GIVEN a path that is not a store path and does not resolve to one
  /// WHEN the module asks for its store path
  /// THEN there is none, rather than a key built from whatever was there
  ///
  /// The refusal is `StorePath::parse`'s, and it is the same one the
  /// fact store performs before it will key a closure size. A generation
  /// directory whose link is broken used to reach `nix path-info` as a
  /// bare argument and come back with nothing, which is a subprocess
  /// spent to learn what the grammar already said.
  #[test]
  fn a_link_outside_the_store_yields_no_store_path() {
    assert!(store_path_of(Path::new("/tmp/not-a-store-path")).is_none());
  }
}
