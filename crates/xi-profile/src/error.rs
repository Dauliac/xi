//! Why a profile could not be read, in terms an operator can act on.
//!
//! # Why not `thiserror`
//!
//! Because the derive would own the one decision this type exists to
//! make, which is the wording. Every variant here is read by a person
//! deciding whether their profile is broken or xi is, and
//! `tests/bdd_manifest_discipline.rs` would have had to argue for a
//! dependency whose contribution is a `Display` impl for four variants.
//! The impl is twenty lines and it is written where a reader of the
//! variants will find it.

use std::{
  error::Error,
  fmt::{self, Display, Formatter},
  path::PathBuf,
};

/// A profile xi could not turn into an element list.
///
/// Every variant names the path it is about. A message that says "the
/// manifest is malformed" without saying which manifest is a message an
/// operator cannot act on, and on a machine with a system profile, a
/// user profile and a home-manager profile there are at least three
/// candidates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
  /// The directory holds neither `manifest.json` nor `manifest.nix`.
  ///
  /// Which is what a path that is not a profile at all looks like, so
  /// this is the variant a mistyped `--profile` lands on.
  NoManifest {
    /// The directory that was looked in.
    profile: PathBuf,
  },
  /// The manifest could not be read off the disk.
  Io {
    /// The file that would not open.
    path:    PathBuf,
    /// What the operating system said.
    because: String,
  },
  /// The manifest is there and is not what its format says it should be.
  Malformed {
    /// The file that did not parse.
    path:    PathBuf,
    /// Which expectation it broke.
    because: String,
  },
  /// The manifest declares a `version` this adapter does not read.
  ///
  /// Separate from [`Self::Malformed`] because the two call for
  /// different actions. A malformed manifest is damage; an unsupported
  /// version is a profile written by a nix newer or older than the
  /// adapter, and the number is the thing worth printing.
  UnsupportedVersion {
    /// The file that declared it.
    path:    PathBuf,
    /// What it declared.
    version: u64,
  },
}

impl Display for Unreadable {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    match self {
      Self::NoManifest { profile } => {
        write!(
          f,
          "{} holds neither manifest.json nor manifest.nix, so it is not a \
           nix profile",
          profile.display()
        )
      },
      Self::Io { path, because } => {
        write!(f, "{} could not be read: {because}", path.display())
      },
      Self::Malformed { path, because } => {
        write!(f, "{} is not a profile manifest: {because}", path.display())
      },
      Self::UnsupportedVersion { path, version } => {
        write!(
          f,
          "{} declares manifest version {version}, which this build of xi \
           does not read",
          path.display()
        )
      },
    }
  }
}

impl Error for Unreadable {}
