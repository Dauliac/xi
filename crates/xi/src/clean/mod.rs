pub mod args;

use std::{
  collections::{BTreeMap, HashMap},
  fmt,
  path::{Path, PathBuf},
  sync::LazyLock,
  time::SystemTime,
};

use color_eyre::{
  Result,
  eyre::{Context, ContextCompat, bail, eyre},
};
use nix::{
  errno::Errno,
  fcntl::AtFlags,
  unistd::{AccessFlags, faccessat},
};
use regex::Regex;
use tracing::{Level, debug, info, instrument, span, warn};
use walkdir::WalkDir;
use xi_core::{
  command::{Command, ElevationStrategy, find_real_nix_binary},
  prompt::Confirmation,
  sink::{Sink, Stream},
};

// Nix impl:
// https://github.com/NixOS/nix/blob/master/src/nix-collect-garbage/nix-collect-garbage.cc

static DIRENV_REGEX: LazyLock<Regex> = LazyLock::new(|| {
  #[allow(clippy::expect_used)]
  Regex::new(r".*/(?:\.direnv|direnv/layouts)/.*")
    .expect("Failed to compile direnv regex")
});

static GENERATION_REGEX: LazyLock<Regex> = LazyLock::new(|| {
  #[allow(clippy::expect_used)]
  Regex::new(r"^(.*)-(\d+)-link$").expect("Failed to compile generation regex")
});

const AUTO_GCROOTS_DIR: &str = "/nix/var/nix/gcroots/auto";

#[derive(Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
struct Generation {
  number:        u32,
  last_modified: SystemTime,
  path:          PathBuf,
}

type ToBeRemoved = bool;
// BTreeMap to automatically sort generations by id
type GenerationsTagged = BTreeMap<Generation, ToBeRemoved>;
type ProfilesTagged = HashMap<PathBuf, GenerationsTagged>;

#[derive(Debug)]
struct GcRootTagged {
  src: PathBuf,
  dst: PathBuf,
  tbr: ToBeRemoved,
}

/// Filter paths to only include existing directories, logging warnings for
/// missing ones
fn filter_existing_dirs<I>(paths: I) -> impl Iterator<Item = PathBuf>
where
  I: IntoIterator<Item = PathBuf>,
{
  paths.into_iter().filter_map(|path| {
    if path.is_dir() {
      Some(path)
    } else {
      warn!("Profiles directory not found, skipping: {}", path.display());
      None
    }
  })
}

impl args::CleanMode {
  /// Run the clean operation for the selected mode.
  ///
  /// # Errors
  ///
  /// Returns an error if any IO, Nix, or environment operation fails.
  ///
  /// # Panics
  ///
  /// Panics if the current user's UID cannot be resolved to a user. For
  /// example, if  `User::from_uid(uid)` returns `None`.
  pub fn run(&self, elevate: ElevationStrategy) -> Result<()> {
    self.run_to(elevate, &Sink::stdio())
  }

  /// [`args::CleanMode::run`], with the sink supplied: the injectable
  /// half, so a test can assert on the plan this prints with no terminal.
  ///
  /// # Errors
  ///
  /// As [`args::CleanMode::run`].
  ///
  /// # Panics
  ///
  /// As [`args::CleanMode::run`].
  pub fn run_to(&self, elevate: ElevationStrategy, sink: &Sink) -> Result<()> {
    let mut profiles = Vec::new();
    let mut gcroots_tagged = Vec::new();
    let now = SystemTime::now();
    let mut is_profile_clean = false;

    // What profiles to clean depending on the call mode
    let uid = nix::unistd::Uid::effective();
    let args = match self {
      Self::Profile(args) => {
        profiles.push(args.profile.clone());
        is_profile_clean = true;
        &args.common
      },
      Self::All(args) => {
        if !uid.is_root() {
          xi_core::util::self_elevate(elevate);
        }

        let paths_to_check = [
          PathBuf::from("/nix/var/nix/profiles"),
          PathBuf::from("/nix/var/nix/profiles/per-user"),
        ];

        profiles.extend(filter_existing_dirs(paths_to_check).flat_map(
          |path| {
            if path.ends_with("per-user") {
              path
                .read_dir()
                .map(|read_dir| {
                  read_dir
                    .filter_map(std::result::Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir())
                    .flat_map(profiles_in_dir)
                    .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            } else {
              profiles_in_dir(path)
            }
          },
        ));

        // Most unix systems start regular users at uid 1000+, but macos is
        // special at 501+ https://en.wikipedia.org/wiki/User_identifier
        let uid_min = if cfg!(target_os = "macos") { 501 } else { 1000 };
        let uid_max = uid_min + 100;
        debug!("Scanning XDG profiles for users 0, {uid_min}-{uid_max}");

        // Check root user (uid 0)
        if let Some(user) =
          nix::unistd::User::from_uid(nix::unistd::Uid::from_raw(0))?
        {
          debug!(?user, "Adding XDG profiles for root user");
          let user_profiles_path = user.dir.join(".local/state/nix/profiles");
          if user_profiles_path.is_dir() {
            profiles.extend(profiles_in_dir(user_profiles_path));
          }
        }

        // Check regular users in the expected range
        for uid in uid_min..uid_max {
          if let Some(user) =
            nix::unistd::User::from_uid(nix::unistd::Uid::from_raw(uid))?
          {
            debug!(?user, "Adding XDG profiles for user");
            let user_profiles_path = user.dir.join(".local/state/nix/profiles");
            if user_profiles_path.is_dir() {
              profiles.extend(profiles_in_dir(user_profiles_path));
            }
          }
        }
        args
      },
      Self::User(args) => {
        if uid.is_root() {
          bail!("xi clean user: don't run me as root!");
        }
        let user = nix::unistd::User::from_uid(uid)?
          .ok_or_else(|| eyre!("User not found for uid {}", uid))?;
        let home_dir = PathBuf::from(std::env::var("HOME")?);

        let paths_to_check = [
          home_dir.join(".local/state/nix/profiles"),
          PathBuf::from("/nix/var/nix/profiles/per-user").join(&user.name),
        ];

        profiles.extend(
          filter_existing_dirs(paths_to_check).flat_map(profiles_in_dir),
        );

        if profiles.is_empty() {
          warn!(
            "No active profile directories found for the current user. \
             Nothing to clean."
          );
        }

        args
      },
    };

    // Use mutation to raise errors as they come
    let mut profiles_tagged = ProfilesTagged::new();
    for p in profiles {
      profiles_tagged.insert(
        p.clone(),
        cleanable_generations(&p, args.keep, args.keep_since)?,
      );
    }

    // Query gcroots
    let regexes = &[&*DIRENV_REGEX][..usize::from(!args.no_direnv)];
    let mut orphan_gcroots: Vec<PathBuf> = Vec::new();

    if !is_profile_clean && !args.no_gcroots {
      let dirfd = nix::fcntl::open(
        ".",
        nix::fcntl::OFlag::O_DIRECTORY,
        nix::sys::stat::Mode::empty(),
      )?;

      for entry in WalkDir::new("/nix/var/nix/gcroots")
        .follow_links(false)
        .same_file_system(!args.cross_filesystems)
        .into_iter()
        .filter_map(|e| {
          e.map_err(|err| {
            warn!(?err, "gcroot walk error");
          })
          .ok()
        })
        .filter(|e| e.path().is_symlink())
      {
        let src = entry.path().to_path_buf();
        let dst = src.read_link().wrap_err("Reading symlink destination")?;
        let span = span!(Level::TRACE, "gcroot detection", ?dst);
        let _entered = span.enter();
        debug!(?src);

        if !dst.is_symlink() && !dst.exists() {
          debug!(
            ?src,
            "gcroot is orphaned (dst missing), tagging for removal"
          );
          orphan_gcroots.push(src);
          continue;
        }

        if !gcroot_matches_filter(&src, &dst, regexes) {
          debug!("dst doesn't match any gcroot filter, skipping");
          continue;
        }

        match faccessat(
          &dirfd,
          &dst,
          AccessFlags::F_OK | AccessFlags::W_OK,
          AtFlags::AT_SYMLINK_NOFOLLOW,
        ) {
          Ok(()) => {
            if dst.metadata().is_err() {
              debug!(?dst, "gcroot target already GC'd, tagging for removal");
              gcroots_tagged.push(GcRootTagged {
                src,
                dst,
                tbr: true,
              });
            } else if args.keep_one
              && DIRENV_REGEX.is_match(&dst.to_string_lossy())
            {
              gcroots_tagged.push(GcRootTagged {
                src,
                dst,
                tbr: false,
              });
            } else {
              let dur = now.duration_since(
                dst
                  .symlink_metadata()
                  .wrap_err("Reading gcroot metadata")?
                  .modified()?,
              );
              debug!(?dur);
              match dur {
                Err(err) => {
                  warn!(?err, ?now, "Failed to compare time!");
                },
                Ok(val) if val <= args.keep_since.into() => {
                  gcroots_tagged.push(GcRootTagged {
                    src,
                    dst,
                    tbr: false,
                  });
                },
                Ok(_) => {
                  gcroots_tagged.push(GcRootTagged {
                    src,
                    dst,
                    tbr: true,
                  });
                },
              }
            }
          },
          Err(Errno::ENOENT) => {
            debug!(
              ?src,
              "gcroot is orphaned (dst missing), tagging for removal"
            );
            orphan_gcroots.push(src);
          },
          Err(Errno::EACCES) => {
            debug!("dst not writable, skipping");
          },
          Err(errno) => {
            bail!(
              eyre!("Checking access for gcroot {:?}, unknown error", dst)
                .wrap_err(errno)
            )
          },
        }
      }
    }

    // Present the user the information about the paths to clean.
    //
    // The three-letter tags carry the verdict now that the ink is gone
    // (task 14.2): `RE`, `OK` and `DEL` used to be magenta, green and
    // red, and the `legend:` block below exists precisely so the words
    // survive without the colour. `OK ` keeps its trailing space so the
    // tag column stays three wide against `DEL`.
    sink.blank(Stream::Out);
    sink.line(Stream::Out, "Welcome to xi clean");
    sink.line(
      Stream::Out,
      format_args!("Keeping {} generation(s)", args.keep),
    );
    sink.line(
      Stream::Out,
      format_args!("Keeping paths newer than {}", args.keep_since),
    );
    if args.keep_one {
      sink.line(Stream::Out, "Keeping all active direnv gcroots");
    }
    if args.no_direnv {
      sink.line(Stream::Out, "Skipping all direnv gcroots");
    }
    sink.blank(Stream::Out);
    sink.line(Stream::Out, "legend:");
    sink.line(Stream::Out, "RE: path regular expression to be matched");
    sink.line(Stream::Out, "OK: path to be kept");
    sink.line(Stream::Out, "DEL: path to be removed");
    sink.blank(Stream::Out);
    if !orphan_gcroots.is_empty() {
      sink.line(Stream::Out, "orphaned gcroots");
      for path in &orphan_gcroots {
        sink.line(
          Stream::Out,
          format_args!("- DEL {}", path.to_string_lossy()),
        );
      }
      sink.blank(Stream::Out);
    }
    if !gcroots_tagged.is_empty() {
      sink.line(Stream::Out, "gcroots");
      for re in regexes {
        sink.line(Stream::Out, format_args!("- RE  {}", re.as_str()));
      }
      sink.line(Stream::Out, "- RE  /nix/store direct children");
      for gcroot in &gcroots_tagged {
        if gcroot.tbr {
          sink.line(
            Stream::Out,
            format_args!("- DEL {}", gcroot.dst.to_string_lossy()),
          );
        } else {
          sink.line(
            Stream::Out,
            format_args!("- OK  {}", gcroot.dst.to_string_lossy()),
          );
        }
      }
      sink.blank(Stream::Out);
    }
    for (profile, generations_tagged) in &profiles_tagged {
      sink.line(Stream::Out, profile.to_string_lossy());
      for (generation, tbr) in generations_tagged.iter().rev() {
        if *tbr {
          sink.line(
            Stream::Out,
            format_args!("- DEL {}", generation.path.to_string_lossy()),
          );
        } else {
          sink.line(
            Stream::Out,
            format_args!("- OK  {}", generation.path.to_string_lossy()),
          );
        }
      }
      sink.blank(Stream::Out);
    }

    // Clean the paths
    Confirmation::new("Confirm the cleanup plan?")
      .assume_yes_when(!args.ask)
      .ask_or_refuse("User rejected the cleanup plan")?;

    if !args.dry {
      for gcroot in &gcroots_tagged {
        if gcroot.tbr {
          remove_path_nofail(gcroot_path_to_remove(gcroot));
        }
      }

      for path in &orphan_gcroots {
        remove_path_nofail(path);
      }

      for generations_tagged in profiles_tagged.values() {
        for (generation, tbr) in generations_tagged.iter().rev() {
          if *tbr {
            remove_path_nofail(&generation.path);
          }
        }
      }
    }

    if !args.no_gc {
      let mut gc_args = vec!["store", "gc"];
      if let Some(ref max) = args.max {
        gc_args.push("--max");
        gc_args.push(max.as_str());
      }
      Command::new(find_real_nix_binary())
        .args(gc_args)
        .dry(args.dry)
        .message("Performing garbage collection on the nix store")
        .show_output(true)
        .with_required_env()
        .run()?;
    }

    if args.optimise {
      Command::new("nix-store")
        .arg("--optimise")
        .dry(args.dry)
        .message("Optimising the nix store")
        .show_output(true)
        .with_required_env()
        .run()?;
    }

    Ok(())
  }
}

#[instrument(ret, level = "debug")]
fn profiles_in_dir<P: AsRef<Path> + fmt::Debug>(dir: P) -> Vec<PathBuf> {
  let mut res = Vec::new();
  let dir = dir.as_ref();

  match dir.read_dir() {
    Ok(read_dir) => {
      for entry in read_dir {
        match entry {
          Ok(e) => {
            let path = e.path();

            if let Ok(dst) = path.read_link() {
              let name = if let Some(f) = dst.file_name() {
                f.to_string_lossy()
              } else {
                warn!("Failed to get filename for {dst:?}");
                continue;
              };

              if GENERATION_REGEX.captures(&name).is_some() {
                res.push(path);
              }
            }
          },
          Err(error) => {
            warn!(?dir, ?error, "Failed to read folder element");
          },
        }
      }
    },
    Err(error) => {
      warn!(?dir, ?error, "Failed to read profiles directory");
    },
  }

  res
}

#[instrument(err, level = "debug")]
fn cleanable_generations(
  profile: &Path,
  keep: u32,
  keep_since: humantime::Duration,
) -> Result<GenerationsTagged> {
  let name = profile
    .file_name()
    .context("Checking profile's name")?
    .to_str()
    .context("Profile name is not valid UTF-8")?;

  let mut result = GenerationsTagged::new();

  for entry in profile
    .parent()
    .context("Reading profile's parent dir")?
    .read_dir()
    .context("Reading profile's generations")?
  {
    let path = entry?.path();
    let captures = {
      let file_name = path.file_name().context("Failed to get filename")?;
      let file_name_str =
        file_name.to_str().context("Filename is not valid UTF-8")?;
      GENERATION_REGEX.captures(file_name_str)
    };

    if let Some(caps) = captures {
      // Check if this generation belongs to the current profile
      if let Some(profile_name) = caps.get(1)
        && profile_name.as_str() != name
      {
        continue;
      }
      if let Some(number) = caps.get(2) {
        let last_modified = path
          .symlink_metadata()
          .context("Checking symlink metadata")?
          .modified()
          .context("Reading modified time")?;

        result.insert(
          Generation {
            number: number
              .as_str()
              .parse()
              .context("Failed to parse generation number")?,
            last_modified,
            path,
          },
          true,
        );
      }
    }
  }

  let now = SystemTime::now();
  for (generation, tbr) in &mut result {
    match now.duration_since(generation.last_modified) {
      Err(err) => {
        warn!(?err, ?now, ?generation, "Failed to compare time!");
      },
      Ok(val) if val <= keep_since.into() => {
        *tbr = false;
      },
      Ok(_) => {},
    }
  }

  for (_, tbr) in result.iter_mut().rev().take(keep as _) {
    *tbr = false;
  }

  debug!("{:#?}", result);
  Ok(result)
}

fn is_nix_store_direct_child(path: &Path) -> bool {
  path
    .strip_prefix("/nix/store")
    .is_ok_and(|suffix| suffix.components().count() == 1)
}

/// Whether `dst` is itself a nix profile generation symlink (e.g.
/// `home-manager-10-link`, `profile-276-link`), as opposed to a one-off
/// build artifact like `./result` or a `.direnv` layout link.
///
/// An indirect gcroot under `/nix/var/nix/gcroots/auto/` that targets one
/// of these protects a generation whose lifecycle is already decided by
/// [`cleanable_generations`]'s own `keep`/`keep_since` logic elsewhere in
/// this module. It must never also be subject to this function's
/// separate, blunter age-based staleness heuristic - for a profile that
/// lives outside `/nix/var/nix/profiles` (e.g. an XDG-state-home profile
/// such as `~/.local/state/nix/profiles/home-manager`), this indirect
/// root is the *only* thing keeping that generation reachable; deleting
/// it here, right before `nix store gc` runs, would GC away a generation
/// the keep logic just decided to retain.
fn is_profile_generation_link(dst: &Path) -> bool {
  dst
    .file_name()
    .and_then(|name| name.to_str())
    .is_some_and(|name| GENERATION_REGEX.is_match(name))
}

fn gcroot_matches_filter(src: &Path, dst: &Path, regexes: &[&Regex]) -> bool {
  if is_profile_generation_link(dst) {
    return false;
  }

  let resolved_dst = if dst.is_symlink() {
    dst.read_link().unwrap_or_else(|_| dst.to_path_buf())
  } else {
    dst.to_path_buf()
  };

  regexes
    .iter()
    .any(|next| next.is_match(&dst.to_string_lossy()))
    || (is_auto_gcroot_entry(src) && is_nix_store_direct_child(&resolved_dst))
}

fn is_auto_gcroot_entry(path: &Path) -> bool {
  path.starts_with(AUTO_GCROOTS_DIR)
}

fn gcroot_path_to_remove(gcroot: &GcRootTagged) -> &Path {
  &gcroot.src
}

fn remove_path_nofail(path: &Path) {
  info!("Removing {}", path.to_string_lossy());
  if let Err(err) = std::fs::remove_file(path) {
    warn!(?path, ?err, "Failed to remove path");
  }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
  use super::*;

  #[test]
  fn store_direct_child_accepts_top_level_entry() {
    assert!(is_nix_store_direct_child(Path::new(
      "/nix/store/abc123zzz-foo-1.0"
    )));
  }

  #[test]
  fn store_direct_child_rejects_nested_path() {
    assert!(!is_nix_store_direct_child(Path::new(
      "/nix/store/abc123zzz-foo-1.0/bin/foo"
    )));
  }

  #[test]
  fn store_direct_child_rejects_store_root_itself() {
    assert!(!is_nix_store_direct_child(Path::new("/nix/store")));
  }

  #[test]
  fn store_direct_child_rejects_unrelated_paths() {
    assert!(!is_nix_store_direct_child(Path::new("/home/user/result")));
    assert!(!is_nix_store_direct_child(Path::new("/result")));
    assert!(!is_nix_store_direct_child(Path::new(
      "/nix/store-backup/abc"
    )));
  }

  #[test]
  fn direnv_regex_matches_dotdirenv_subpath() {
    assert!(DIRENV_REGEX.is_match("/home/user/project/.direnv/python3.11"));
  }

  #[test]
  fn direnv_regex_matches_layouts_subpath() {
    assert!(
      DIRENV_REGEX.is_match("/home/user/project/direnv/layouts/python3.11")
    );
  }

  #[test]
  fn direnv_regex_rejects_result_and_store_paths() {
    assert!(!DIRENV_REGEX.is_match("/home/user/project/result"));
    assert!(!DIRENV_REGEX.is_match("/nix/store/abc123zzz-foo-1.0"));
  }

  #[test]
  fn gcroot_filter_passes_direnv_path() {
    let src = Path::new("/nix/var/nix/gcroots/project-direnv");
    let dst = Path::new("/home/user/project/.direnv/something");
    let regexes = [&*DIRENV_REGEX];
    assert!(gcroot_matches_filter(src, dst, &regexes));
  }

  #[test]
  fn gcroot_filter_passes_auto_store_direct_child() {
    let src = Path::new("/nix/var/nix/gcroots/auto/example");
    let dst = Path::new("/nix/store/abc123zzz-foo-1.0");
    let regexes = [&*DIRENV_REGEX];
    assert!(gcroot_matches_filter(src, dst, &regexes));
  }

  #[test]
  fn profile_generation_link_name_is_recognized() {
    assert!(is_profile_generation_link(Path::new(
      "/home/user/.local/state/nix/profiles/home-manager-10-link"
    )));
    assert!(is_profile_generation_link(Path::new(
      "/nix/var/nix/profiles/system-manager-3-link"
    )));
  }

  #[test]
  fn non_generation_link_name_is_not_a_profile_generation_link() {
    assert!(!is_profile_generation_link(Path::new(
      "/nix/store/abc123zzz-foo-1.0"
    )));
    assert!(!is_profile_generation_link(Path::new(
      "/home/user/project/result"
    )));
  }

  #[test]
  fn gcroot_filter_never_prunes_an_indirect_root_protecting_a_profile_generation()
   {
    // The shape that caused real data loss: an indirect root under
    // `/nix/var/nix/gcroots/auto/` whose target is an XDG-state-home
    // profile generation link (e.g. home-manager driven by
    // system-manager, which has no `/nix/var/nix/profiles` entry of its
    // own). Even though its resolved destination is a direct
    // `/nix/store` child - the same shape
    // `gcroot_filter_passes_auto_store_direct_child` asserts IS prunable
    // for a one-off build result - this one must never match, because
    // deleting it would orphan a generation the keep/keep-since generation
    // logic already decided to retain.
    let src = Path::new("/nix/var/nix/gcroots/auto/example");
    let dst =
      Path::new("/home/user/.local/state/nix/profiles/home-manager-10-link");
    let regexes = [&*DIRENV_REGEX];
    assert!(!gcroot_matches_filter(src, dst, &regexes));
  }

  #[test]
  fn gcroot_filter_rejects_non_auto_store_direct_child() {
    let src = Path::new("/nix/var/nix/gcroots/current-system");
    let dst = Path::new("/nix/store/abc123zzz-foo-1.0");
    let regexes = [&*DIRENV_REGEX];
    assert!(!gcroot_matches_filter(src, dst, &regexes));
  }

  #[test]
  fn gcroot_filter_passes_auto_symlink_to_store_direct_child() {
    let dir = tempfile::tempdir().expect("tempdir");
    let link = dir.path().join("result");
    std::os::unix::fs::symlink("/nix/store/abc123zzz-foo-1.0", &link)
      .expect("symlink");

    let src = Path::new("/nix/var/nix/gcroots/auto/example");
    let regexes = [&*DIRENV_REGEX];
    assert!(gcroot_matches_filter(src, &link, &regexes));
  }

  #[test]
  fn direct_store_filter_is_limited_to_auto_gcroots() {
    assert!(is_auto_gcroot_entry(Path::new(
      "/nix/var/nix/gcroots/auto/example"
    )));
    assert!(!is_auto_gcroot_entry(Path::new(
      "/nix/var/nix/gcroots/current-system"
    )));
    assert!(!is_auto_gcroot_entry(Path::new(
      "/nix/var/nix/gcroots/booted-system"
    )));
    assert!(!is_auto_gcroot_entry(Path::new(
      "/nix/var/nix/gcroots/profiles/system"
    )));
  }

  #[test]
  fn gcroot_cleanup_removes_source_not_system_destination() {
    let gcroot = GcRootTagged {
      src: PathBuf::from("/nix/var/nix/gcroots/auto/example"),
      dst: PathBuf::from("/run/current-system"),
      tbr: true,
    };

    assert_eq!(
      gcroot_path_to_remove(&gcroot),
      Path::new("/nix/var/nix/gcroots/auto/example")
    );
    assert_ne!(gcroot_path_to_remove(&gcroot), gcroot.dst.as_path());
  }

  #[test]
  fn gcroot_cleanup_removes_source_not_profile_destination() {
    let gcroot = GcRootTagged {
      src: PathBuf::from("/nix/var/nix/gcroots/auto/example"),
      dst: PathBuf::from("/nix/var/nix/profiles/system-2-link"),
      tbr: true,
    };

    assert_eq!(
      gcroot_path_to_remove(&gcroot),
      Path::new("/nix/var/nix/gcroots/auto/example")
    );
    assert_ne!(gcroot_path_to_remove(&gcroot), gcroot.dst.as_path());
  }

  #[test]
  fn gcroot_filter_rejects_arbitrary_path() {
    let src = Path::new("/nix/var/nix/gcroots/auto/example");
    let dst = Path::new("/home/user/some-random-link");
    let regexes = [&*DIRENV_REGEX];
    assert!(!gcroot_matches_filter(src, dst, &regexes));
  }

  #[test]
  fn missing_path_triggers_case_a_condition() {
    let dir = tempfile::tempdir().expect("tempdir");
    let gone = dir.path().join("gone");
    assert!(!gone.is_symlink() && !gone.exists());
  }

  #[test]
  fn broken_symlink_does_not_trigger_case_a() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("gone");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    assert!(link.is_symlink());
    assert!(!link.exists());
    assert!(link.is_symlink() || link.exists());
  }

  #[test]
  fn broken_symlink_metadata_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("gone");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");

    assert!(link.is_symlink(), "symlink should exist");
    assert!(
      link.metadata().is_err(),
      "following broken symlink should fail"
    );
  }

  #[test]
  fn live_symlink_metadata_succeeds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("real");
    std::fs::write(&target, b"").expect("write");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");

    assert!(link.is_symlink(), "symlink should exist");
    assert!(
      link.metadata().is_ok(),
      "live symlink metadata should succeed"
    );
  }
}
