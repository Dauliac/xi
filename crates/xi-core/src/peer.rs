//! Who is on the other end of a Unix socket, and may they ask?
//!
//! Every xi daemon's access control used to be incidental: nothing
//! checked the caller, and the only thing keeping a stranger out was
//! whatever mode the containing directory happened to have. That is
//! survivable while a daemon runs as the same user as its clients. It
//! is not survivable the moment one runs privileged, which is the
//! direction `xi system`'s daemon is going.
//!
//! So authorization lives here, in one place, and is explicit:
//!
//! - [`socket_dir_mode`] and [`socket_mode`] make the filesystem permissions
//!   deliberate instead of inherited from the umask.
//! - [`Peer::of`] reads the kernel's own view of the caller through
//!   `SO_PEERCRED`, which cannot be forged by the client.
//! - [`Policy`] decides, and a daemon states its policy once at startup rather
//!   than re-deriving it per request.
//!
//! `SO_PEERCRED` is the right primitive here precisely because the
//! kernel fills it in at `connect()` time: unlike anything in the
//! message body, a client cannot lie about it.

use std::{
  fs,
  io,
  os::{fd::AsFd, unix::fs::PermissionsExt as _},
  path::Path,
};

use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
use tracing::warn;

/// Mode for a directory that holds a socket only its owner may reach.
///
/// Owner-only, and `x` matters as much as `r`: a directory a stranger
/// cannot traverse is one whose socket they cannot connect to,
/// whatever the socket's own mode says.
pub const DIR_PRIVATE: u32 = 0o700;

/// Mode for a directory whose socket a group may reach but not
/// replace.
///
/// Deliberately not group-writable. Write permission on a directory
/// governs unlink and create, so a group-writable socket directory
/// lets any member delete the socket and bind their own in its place,
/// which is impersonation of the daemon rather than access to it.
pub const DIR_GROUP_READABLE: u32 = 0o750;

/// Mode for a socket only its owner may connect to.
pub const SOCK_PRIVATE: u32 = 0o600;

/// Mode for a socket its owner and group may connect to.
pub const SOCK_GROUP: u32 = 0o660;

/// The kernel's view of the process on the other end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer {
  /// Effective user id of the caller.
  pub uid: u32,
  /// Effective group id of the caller.
  pub gid: u32,
  /// Caller's process id, for logging only. Never authorize on this:
  /// a pid is reusable and racy.
  pub pid: i32,
}

impl Peer {
  /// Ask the kernel who connected.
  ///
  /// # Errors
  ///
  /// Returns the `getsockopt` failure. A caller that cannot be
  /// identified must be refused, never assumed friendly.
  pub fn of(stream: &impl AsFd) -> io::Result<Self> {
    let cred = getsockopt(stream, PeerCredentials)
      .map_err(|errno| io::Error::from_raw_os_error(errno as i32))?;

    Ok(Self {
      uid: cred.uid(),
      gid: cred.gid(),
      pid: cred.pid(),
    })
  }
}

/// Who a daemon is willing to serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
  /// Only the user the daemon runs as, plus root.
  ///
  /// Root is admitted because refusing it buys nothing: a process
  /// that is already root can read the daemon's memory, replace its
  /// binary, or simply do the work itself.
  OwnerOnly {
    /// The uid the daemon runs as.
    owner: u32,
  },
  /// The owner, root, or any member of one specific group.
  ///
  /// For a privileged daemon that deliberately delegates to an
  /// operator group.
  OwnerOrGroup {
    /// The uid the daemon runs as.
    owner: u32,
    /// The group whose members may call.
    group: u32,
  },
}

impl Policy {
  /// The policy for a daemon serving only itself.
  #[must_use]
  pub fn owner_only() -> Self {
    Self::OwnerOnly {
      owner: nix::unistd::getuid().as_raw(),
    }
  }

  /// Whether `peer` may be served.
  #[must_use]
  pub const fn admits(self, peer: Peer) -> bool {
    if peer.uid == 0 {
      return true;
    }

    match self {
      Self::OwnerOnly { owner } => peer.uid == owner,
      Self::OwnerOrGroup { owner, group } => {
        peer.uid == owner || peer.gid == group
      },
    }
  }

  /// Identify the caller and decide, logging a refusal.
  ///
  /// Returns `false` when the caller cannot be identified at all,
  /// because an unidentifiable peer is exactly the case that must not
  /// be given the benefit of the doubt.
  #[must_use]
  pub fn authorize(self, stream: &impl AsFd) -> bool {
    match Peer::of(stream) {
      Ok(peer) if self.admits(peer) => true,
      Ok(peer) => {
        warn!(
          "[daemon] refused connection from uid {} gid {} (pid {})",
          peer.uid, peer.gid, peer.pid
        );
        false
      },
      Err(err) => {
        warn!("[daemon] refused unidentifiable peer: {err}");
        false
      },
    }
  }
}

/// Create `dir` if needed and pin its mode.
///
/// Called before binding, not after: between `bind` and a later
/// `chmod` the socket is reachable by whoever the umask allowed, and
/// a directory a stranger cannot traverse closes that window.
///
/// # Errors
///
/// Returns the filesystem error.
pub fn socket_dir_mode(dir: &Path, mode: u32) -> io::Result<()> {
  fs::create_dir_all(dir)?;
  fs::set_permissions(dir, fs::Permissions::from_mode(mode))
}

/// Pin a bound socket's mode.
///
/// # Errors
///
/// Returns the filesystem error.
pub fn socket_mode(socket: &Path, mode: u32) -> io::Result<()> {
  fs::set_permissions(socket, fs::Permissions::from_mode(mode))
}

/// Create a socket directory that a group may enter but not write.
///
/// The group is inherited from `dir`'s parent, which is how a daemon
/// keeps serving the operator group its state directory already
/// names without having to be told the group's id.
///
/// Failing to inherit the group is survivable and deliberately does
/// not fail the daemon: the mode is still applied, so the outcome is
/// a socket directory that is *more* restrictive than intended rather
/// than less. A security control that fails open on a chown error
/// would be worse than one that occasionally locks the group out.
///
/// # Errors
///
/// Returns an error only if the directory cannot be created or its
/// mode cannot be set.
pub fn socket_dir_inheriting_group(dir: &Path, mode: u32) -> io::Result<()> {
  fs::create_dir_all(dir)?;

  if let Some(parent) = dir.parent() {
    match fs::metadata(parent) {
      Ok(meta) => {
        use std::os::unix::fs::MetadataExt as _;

        let gid = nix::unistd::Gid::from_raw(meta.gid());
        if let Err(err) = nix::unistd::chown(dir, None, Some(gid)) {
          warn!(
            "[daemon] could not give {} the group of its parent: {err}",
            dir.display()
          );
        }
      },
      Err(err) => {
        warn!("[daemon] could not read {}: {err}", parent.display());
      },
    }
  }

  // After the chown, never before: changing ownership clears the
  // set-user-id and set-group-id bits.
  fs::set_permissions(dir, fs::Permissions::from_mode(mode))
}

/// The group that owns `path`, for building a [`Policy`].
///
/// # Errors
///
/// Returns the filesystem error.
pub fn group_of(path: &Path) -> io::Result<u32> {
  use std::os::unix::fs::MetadataExt as _;

  Ok(fs::metadata(path)?.gid())
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Fine in tests"
  )]

  use super::*;

  const OWNER: u32 = 1000;
  const OTHER: u32 = 1001;
  const GROUP: u32 = 500;

  fn peer(uid: u32, gid: u32) -> Peer {
    Peer { uid, gid, pid: 42 }
  }

  #[test]
  fn owner_only_admits_the_owner_and_refuses_a_stranger() {
    let policy = Policy::OwnerOnly { owner: OWNER };

    assert!(policy.admits(peer(OWNER, GROUP)));
    assert!(!policy.admits(peer(OTHER, GROUP)));
  }

  /// Refusing root would be theatre, not security.
  #[test]
  fn root_is_admitted_by_every_policy() {
    assert!(Policy::OwnerOnly { owner: OWNER }.admits(peer(0, 0)));
    assert!(
      Policy::OwnerOrGroup {
        owner: OWNER,
        group: GROUP,
      }
      .admits(peer(0, 0))
    );
  }

  #[test]
  fn a_group_policy_admits_members_and_still_refuses_outsiders() {
    let policy = Policy::OwnerOrGroup {
      owner: OWNER,
      group: GROUP,
    };

    assert!(policy.admits(peer(OTHER, GROUP)), "a member may call");
    assert!(
      !policy.admits(peer(OTHER, 999)),
      "a non-member with no other claim may not"
    );
  }

  #[test]
  fn the_private_modes_are_not_group_or_world_reachable() {
    assert_eq!(DIR_PRIVATE & 0o077, 0);
    assert_eq!(SOCK_PRIVATE & 0o077, 0);
  }

  /// The squatting fix: group members may connect, but may not
  /// unlink the socket and bind their own in its place.
  #[test]
  fn the_group_socket_dir_is_never_group_writable() {
    assert_eq!(DIR_GROUP_READABLE & 0o020, 0, "no group write on the dir");
    assert_eq!(DIR_GROUP_READABLE & 0o007, 0, "nothing for the world");
    assert_eq!(SOCK_GROUP & 0o007, 0, "nothing for the world");
  }

  #[test]
  fn setting_a_directory_mode_is_idempotent_and_actually_applies() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let nested = dir.path().join("sock.d");

    socket_dir_mode(&nested, DIR_PRIVATE).expect("creates and chmods");
    socket_dir_mode(&nested, DIR_PRIVATE).expect("second call is fine");

    let mode = fs::metadata(&nested)
      .expect("the dir exists")
      .permissions()
      .mode();
    assert_eq!(mode & 0o777, DIR_PRIVATE);
  }
}
