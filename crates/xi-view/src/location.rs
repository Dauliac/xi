//! Location rewriting: the store path, the flake root, and the one place
//! that holds both.
//!
//! Nix prints the store copy of the source. Across the 39 failing corpus
//! captures **0** print a path an operator can open: the headline of
//! `e07-throw` points at
//! `/nix/store/0rw4…-source/cases/eval/e07-throw.nix:11:7`, which is a
//! read-only copy of a file sitting in the operator's own tree. Turning
//! the first into the second needs two facts at the same moment, the
//! store path and the root the store copy was made from, and
//! [`StoreRewrite`] is the only value that carries both.
//!
//! # Both, never one
//!
//! A rewritten location keeps the store path. The openable path is the
//! only one a human can act on; the store path is the only identity that
//! survives a rebuild, and it is what tells an operator *which copy* was
//! evaluated when the answer surprises them. Neither alone is sufficient,
//! so [`StoreRewrite::locate`] writes both into the same value and
//! [`Location`]'s fields are private with no setter: there is no step
//! between building the location and rendering it at which one of the two
//! could be dropped.
//!
//! # Which flakeref form resolved, before anything is rewritten
//!
//! The rewrite is sound only when the store copy was made from a tree on
//! this machine. A `git+file:` or `path:` flakeref copies the operator's
//! own directory, so `<store-entry>/cases/eval/e07-throw.nix` and
//! `<root>/cases/eval/e07-throw.nix` are the same file; a `github:` ref,
//! a tarball or a registry indirection fetched somebody else's tree, and
//! the store copy is the only copy here. [`StoreRewrite::fetched`] is how
//! that second case is said, and it is a distinct constructor rather than
//! an empty string so that "we never asked which form it was" cannot be
//! spelled at all.
//!
//! # What is unrepresentable here
//!
//! - **A rewrite that drops the store path.** [`StoreRewrite::locate`] is the
//!   only constructor that rewrites, it always writes the store path beside the
//!   openable one, and nothing can take it back out.
//! - **A fabricated store identity.** [`Location::on_disk`] and
//!   [`Location::in_argv`] have no parameter a store path could enter through,
//!   which is the same fabrication the always-both rule exists to prevent,
//!   pointed the other way.
//! - **A store path printed twice.** When no local tree answers for the store
//!   copy, the store path *is* the location, and `store` stays empty: a `-->`
//!   and a `:::` carrying identical text is the printed-three-times defect in
//!   miniature.
//! - **A fabricated `file://` link.** [`Location::open_uri`] answers only where
//!   an absolute path was actually known. A relative path plus a guessed
//!   working directory is a link that opens the wrong file, or nothing.

use crate::semantics::{PathKind, PathRef};

/// A place in a file.
///
/// The fields are private because two of them are a pair: a location
/// rewritten away from the store names the store path too, every time.
/// Public fields would make "both, never one" a convention that every
/// future caller has to keep, instead of a property of the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
  /// The path the operator can open, in the spelling they would use.
  path:     PathRef,
  /// Line number, one-based.
  line:     u32,
  /// Column number, one-based, when known.
  column:   Option<u32>,
  /// The store path this was rewritten from, when it was.
  store:    Option<PathRef>,
  /// An absolute path to the file, when one is actually known.
  openable: Option<String>,
}

impl Location {
  /// A file `xi` opened itself: `.xi.toml`, a receipt, a lockfile.
  ///
  /// It is given no store path, because it has none. A file read from
  /// the filesystem has no store identity, and inventing one would be
  /// the same fabrication the always-both rule exists to prevent.
  ///
  /// A store path handed to this constructor stays a store path. That is
  /// the door the rule would otherwise leave open: a store copy spelled
  /// as the operator's own file, with the one identity that survives a
  /// rebuild quietly gone, reached by not calling [`StoreRewrite`] at
  /// all. Here, not asking which flakeref form resolved gets the
  /// unrewritten answer rather than a wrong one.
  #[must_use]
  pub fn on_disk(
    path: impl AsRef<str>,
    line: u32,
    column: Option<u32>,
  ) -> Self {
    let path = path.as_ref();
    if store_inside(path).is_some() {
      return Self {
        path: PathRef::store(path),
        line,
        column,
        store: None,
        openable: Some(path.to_owned()),
      };
    }
    Self {
      path: PathRef::worktree(path.trim_start_matches("./")),
      line,
      column,
      store: None,
      openable: absolute(path),
    }
  }

  /// A span of the command line.
  ///
  /// Argv is one line by construction, so there is no line number to
  /// pass and none to get wrong. It has no store identity either, and no
  /// file to open.
  #[must_use]
  pub fn in_argv(line: impl Into<String>, column: Option<u32>) -> Self {
    Self {
      path: PathRef::argv(line),
      line: 1,
      column,
      store: None,
      openable: None,
    }
  }

  /// A location inside a flake input.
  ///
  /// Nix reports the store path; which input it belongs to comes from
  /// the lock. The path inside the input is *derived* from the store
  /// path rather than passed beside it, so the two cannot disagree, and
  /// the store path is kept: an input's store copy is the only copy on
  /// this machine, which is exactly why it is worth printing.
  #[must_use]
  pub fn in_input(
    input: impl Into<String>,
    store_path: &str,
    line: u32,
    column: Option<u32>,
  ) -> Self {
    let input = input.into();
    match store_inside(store_path) {
      Some(inside) if !inside.is_empty() => {
        Self {
          path: PathRef {
            kind: PathKind::Input { input },
            path: inside.to_owned(),
          },
          line,
          column,
          store: Some(PathRef::store(store_path)),
          openable: Some(store_path.to_owned()),
        }
      },
      // Not a store path, or the store entry is the file itself: there
      // is no second spelling, so there is nothing to print twice.
      _ => {
        Self {
          path: PathRef {
            kind: PathKind::Input { input },
            path: store_path.to_owned(),
          },
          line,
          column,
          store: None,
          openable: absolute(store_path),
        }
      },
    }
  }

  /// The path the operator can open, in the spelling they would use.
  #[must_use]
  pub const fn path(&self) -> &PathRef {
    &self.path
  }

  /// Line number, one-based.
  #[must_use]
  pub const fn line(&self) -> u32 {
    self.line
  }

  /// Column number, one-based, when known.
  #[must_use]
  pub const fn column(&self) -> Option<u32> {
    self.column
  }

  /// The store path this was rewritten from, when it was.
  ///
  /// There is no companion setter and no way to clear it. A renderer
  /// that is handed one prints it; "omit it unless the operator asked
  /// for more detail" has no flag to read, because an operator cannot
  /// ask for a verbosity flag once the build has already failed.
  #[must_use]
  pub const fn store(&self) -> Option<&PathRef> {
    self.store.as_ref()
  }

  /// A `file://` URI for this location, where an absolute path was known.
  ///
  /// `None` for a relative path and for argv. A terminal hyperlink built
  /// from a relative path resolves against whatever the terminal
  /// emulator's own working directory happens to be, which is a link
  /// that opens the wrong file or nothing at all; the plain text beside
  /// it is already correct, so the honest fallback is no link.
  #[must_use]
  pub fn open_uri(&self) -> Option<String> {
    self.openable.as_ref().map(|path| format!("file://{path}"))
  }
}

/// What the flakeref resolved to, which is what decides whether a store
/// path can be rewritten into something an operator can open.
///
/// This is the only value holding both the store path's destination and
/// the flake root, which is why the rewrite lives here rather than in
/// whichever renderer happens to be printing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreRewrite {
  /// The absolute flake root, when the resolved form had one.
  root: Option<String>,
}

impl StoreRewrite {
  /// The flake resolved to a tree on this machine: `git+file:`, `path:`.
  ///
  /// The store copy is a copy of `root`, so a store path under the
  /// copied entry names a file the operator can open and edit.
  ///
  /// A root that is not an absolute path, or is the filesystem root
  /// itself, answers for nothing and is the same as
  /// [`fetched`](Self::fetched). An empty root would otherwise match
  /// every path it was asked about, every absolute path beginning with
  /// it, and the rewrite would join a store subpath onto nothing and
  /// call the result a file.
  #[must_use]
  pub fn local_tree(root: impl AsRef<str>) -> Self {
    let root = root.as_ref().trim_end_matches('/');
    Self {
      root: root.starts_with('/').then(|| root.to_owned()),
    }
  }

  /// The flake was fetched: `github:`, a tarball, a registry indirection.
  ///
  /// The store copy is the only copy on this machine. Nothing is
  /// rewritten, because there is nothing on this disk to rewrite into,
  /// and a path the operator cannot open is better said once than
  /// guessed at.
  #[must_use]
  pub const fn fetched() -> Self {
    Self { root: None }
  }

  /// Place a path nix reported, rewriting it back out of the store when
  /// this form permits it.
  ///
  /// Four shapes go in and no store path goes missing: a store path
  /// under a local tree becomes the working-tree path **with the store
  /// path kept beside it**; a store path with no local tree answering
  /// for it stays the store path; an absolute path already inside the
  /// root becomes relative to it; anything else is passed through.
  ///
  /// The last two carry no store path because none was reported, not
  /// because one was dropped. With `git+file:` nix sometimes prints a
  /// path that is already real, and it names no store copy when it
  /// does; writing one in from the root would be inventing the identity
  /// this module exists to preserve.
  #[must_use]
  pub fn locate(&self, path: &str, line: u32, column: Option<u32>) -> Location {
    let Some(inside) = store_inside(path) else {
      return self.under_root(path, line, column);
    };
    match (self.root.as_deref(), inside) {
      (Some(root), inside) if !inside.is_empty() => {
        Location {
          path: PathRef::worktree(inside),
          line,
          column,
          // The rewrite is lexical: this crate has no filesystem to ask.
          // Keeping the store path beside the answer is what makes that
          // safe - an operator who finds nothing at the openable path can
          // still read the copy that was actually evaluated.
          store: Some(PathRef::store(path)),
          openable: Some(format!("{root}/{inside}")),
        }
      },
      _ => {
        Location {
          path: PathRef::store(path),
          line,
          column,
          // Deliberately empty. The store path is already the location on
          // the line above; repeating it under `:::` would print one fact
          // twice, which is the defect this whole change exists to remove.
          store: None,
          openable: Some(path.to_owned()),
        }
      },
    }
  }

  /// A path that never entered the store, spelled relative to the root
  /// when it is inside it.
  fn under_root(&self, path: &str, line: u32, column: Option<u32>) -> Location {
    self
      .root
      .as_deref()
      .and_then(|root| relative_to(root, path))
      .map_or_else(
        || Location::on_disk(path, line, column),
        |inside| {
          Location {
            path: PathRef::worktree(inside),
            line,
            column,
            store: None,
            openable: Some(path.to_owned()),
          }
        },
      )
  }
}

/// What follows `/nix/store/<entry>/`, with no leading slash.
///
/// `None` for anything that is not a store path at all, which is how a
/// path nix read from the filesystem is told apart from a store copy.
/// `Some("")` when the store entry *is* the file, which has an openable
/// spelling of its own and so is not the same answer.
fn store_inside(path: &str) -> Option<&str> {
  const PREFIX: &str = "/nix/store/";
  let rest = path.strip_prefix(PREFIX)?;
  let entry = rest.split('/').next().unwrap_or(rest);
  if entry.is_empty() {
    return None;
  }
  Some(rest[entry.len()..].trim_start_matches('/'))
}

/// `path` spelled relative to `root`, when it is genuinely inside it.
///
/// The separator is required, so `/home/op/project` is not reported as
/// living inside `/home/op/proj`.
fn relative_to<'a>(root: &str, path: &'a str) -> Option<&'a str> {
  let rest = path.strip_prefix(root)?.strip_prefix('/')?;
  (!rest.is_empty()).then_some(rest)
}

/// The path, if it is absolute and so can be opened without guessing a
/// working directory.
fn absolute(path: &str) -> Option<String> {
  path.starts_with('/').then(|| path.to_owned())
}
