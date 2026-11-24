//! The seam: two formats, one element list.
//!
//! A profile directory carries exactly one of two manifests, and which
//! one it is decides how much xi can say about what is in it.
//!
//! | file | written by | carries provenance |
//! | ---- | ---------- | ------------------ |
//! | `manifest.json` | `nix profile add` | yes, per element |
//! | `manifest.nix` | `nix-env`, home-manager activation | no |
//!
//! Two adapters rather than one, which is the second of the three
//! reasons `design.md` gives for this crate existing: "One adapter would
//! make the seam hypothetical; two make it real." They agree on the type
//! they produce, [`Element`](crate::Element), and disagree only in what
//! they can fill in - which is why an element with no provenance is an
//! [`Absence`](xi_view::Absence) carrying a reason rather than a hole.
//!
//! # What neither adapter does
//!
//! Run nix. A profile is a directory of symlinks with a manifest in it,
//! and reading one needs no subprocess. That matters beyond tidiness:
//! `nix profile list --json` for a `manifest.nix` profile synthesises
//! the fields it can and omits the rest, so a reader built on it sees
//! the same absence with none of the information about *why* - it cannot
//! tell "this profile records no provenance" from "this element had
//! none".

pub mod json;
pub mod nix_env;

use std::path::Path;

use crate::{element::Element, error::Unreadable};

/// Which manifest a profile directory carries.
///
/// The fact that decides the reason for every absence in the profile, so
/// it is read once and held rather than inferred per element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManifestKind {
  /// `manifest.json`, written by `nix profile`.
  Json,
  /// `manifest.nix`, written by `nix-env` or a home-manager activation.
  NixEnv,
}

impl ManifestKind {
  /// The file name this kind is spelled as inside a profile directory.
  #[must_use]
  pub const fn file_name(self) -> &'static str {
    match self {
      Self::Json => "manifest.json",
      Self::NixEnv => "manifest.nix",
    }
  }

  /// Which manifest `profile` carries, when it carries one.
  ///
  /// JSON first, deliberately. A profile that has been written by
  /// `nix profile add` since its last `nix-env` use carries both files,
  /// and the JSON one is the live manifest - nix itself reads it in that
  /// order. Picking the other way round would report an upgraded profile
  /// as having no provenance, which is the exact wrong answer this crate
  /// exists to stop giving.
  #[must_use]
  pub fn of(profile: &Path) -> Option<Self> {
    Self::chosen(|kind| profile.join(kind.file_name()).exists())
  }

  /// The same choice, over any answer to "is this one there".
  ///
  /// Split out so the ORDER is testable without a filesystem. A test
  /// that built two directories to prove which file wins would be
  /// testing `Path::exists`; this one says the thing that is actually
  /// claimed.
  fn chosen(present: impl Fn(Self) -> bool) -> Option<Self> {
    [Self::Json, Self::NixEnv]
      .into_iter()
      .find(|kind| present(*kind))
  }
}

/// Read whichever manifest `profile` carries.
///
/// The seam itself, in five lines: the kind is chosen once, the matching
/// adapter runs, and what comes back is one element list whose provenance
/// says which origin it came from. A caller never names an adapter, which
/// is what makes the two of them a seam rather than two code paths.
///
/// The kind is returned beside the elements because it is a fact about
/// the profile rather than about any element in it, and `xi doctor` needs
/// it: "every element here has no provenance" is a different finding from
/// "this element has none".
///
/// # Errors
///
/// [`Unreadable::NoManifest`] if the directory carries neither file,
/// which is what a mistyped profile path looks like, and whatever the
/// chosen adapter answers otherwise.
pub fn read(
  profile: &Path,
) -> Result<(ManifestKind, Vec<Element>), Unreadable> {
  let kind = ManifestKind::of(profile).ok_or_else(|| {
    Unreadable::NoManifest {
      profile: profile.to_path_buf(),
    }
  })?;
  let path = profile.join(kind.file_name());
  let elements = match kind {
    ManifestKind::Json => json::read(&path)?,
    ManifestKind::NixEnv => nix_env::read(&path)?,
  };
  Ok((kind, elements))
}

/// The package name of a store path, which is everything after the hash.
///
/// `/nix/store/7yl7m843cabknidrmz43sv2295wjn6xm-home-manager-path` is
/// `home-manager-path`. Used where a manifest records a store path and
/// no name, which is every element of a version 2 `manifest.json` and
/// the fallback for a `manifest.nix` entry with no `name` attribute.
///
/// Returns the whole basename when there is no hyphen, rather than
/// nothing: a path that does not look like a store path still names
/// something, and a blank element name is worse than an odd one.
#[must_use]
pub fn store_path_name(path: &str) -> &str {
  let base = path.rsplit('/').next().unwrap_or(path);
  base.split_once('-').map_or(base, |(_hash, name)| name)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_store_path_name_is_everything_after_the_hash() {
    assert_eq!(
      store_path_name(
        "/nix/store/7yl7m843cabknidrmz43sv2295wjn6xm-home-manager-path"
      ),
      "home-manager-path"
    );
  }

  #[test]
  fn a_name_with_hyphens_keeps_all_of_them() {
    assert_eq!(
      store_path_name(
        "/nix/store/h9yk2vzsdxqfazifi47w465lbswqy2p5-nss-cacert-3.121"
      ),
      "nss-cacert-3.121"
    );
  }

  #[test]
  fn a_path_with_no_hyphen_is_its_own_name() {
    assert_eq!(store_path_name("/nix/store/plainname"), "plainname");
  }

  #[test]
  fn json_wins_over_nix_when_a_profile_carries_both() {
    // GIVEN a profile carrying both manifests, which is what an upgrade
    // from nix-env to `nix profile` leaves behind
    // WHEN the kind is chosen
    // THEN it is the JSON one, because that is the live manifest and the
    // nix-env one would report every element as having no provenance
    assert_eq!(ManifestKind::chosen(|_| true), Some(ManifestKind::Json));
  }

  #[test]
  fn a_profile_with_only_the_nix_env_manifest_is_still_a_profile() {
    assert_eq!(
      ManifestKind::chosen(|kind| kind == ManifestKind::NixEnv),
      Some(ManifestKind::NixEnv)
    );
  }

  #[test]
  fn a_directory_with_neither_is_not_a_profile() {
    assert_eq!(ManifestKind::chosen(|_| false), None);
  }
}
