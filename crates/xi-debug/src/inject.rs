//! What the session added to the environment, and where it put it.
//!
//! > The session MUST list every tool, dev shell and path change it
//! > injected. A debug environment that cannot be characterised is not
//! > a debug environment.
//!
//! # The one place in this crate that does not cap
//!
//! Every other list a session shows is bounded: the recap has a line
//! budget, a [`Listing`](xi_view::Listing) states what it dropped. This
//! one is not, and the reason is the requirement above. A capped
//! injection list is a debug environment that cannot be characterised,
//! which is the thing being forbidden, so [`Injections::entries`] hands
//! back everything and there is no limit anywhere near it.
//!
//! That is also why the session draws them as a
//! [`KeyVal`](xi_view::KeyVal) rather than an
//! [`Inventory`](xi_view::Inventory): an inventory group caps its
//! members at [`InventoryGroup::MEMBER_LIMIT`](xi_view::InventoryGroup),
//! which is right for a list whose point is the count and wrong for one
//! whose point is that nothing is missing from it.

use xi_view::PathRef;

/// Where the session's `PATH` comes from.
///
/// # Why this is not a boolean
///
/// Two values today and a third that is plausible: the operator's own
/// interactive `PATH`, for a session that wants the tools they already
/// have rather than the ones xi chose. A boolean would have to be
/// *replaced* to admit it, and replacing a configuration key is a
/// breaking change for every file that set it; a named mode is
/// extended. The spec states the same rule from the configuration side,
/// where the key is a string rather than a `true`/`false`.
///
/// The third mode is deliberately not implemented. Writing it now would
/// be speculative, and the point of the shape is that it costs nothing
/// to add later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PathMode {
  /// The build's own `PATH`, exactly as the derivation had it.
  ///
  /// The debug tools are still injected and still listed; they are
  /// reachable by the absolute path the listing names, and not by
  /// bare name. This is the mode for reproducing what the builder saw.
  Build,
  /// The build's own `PATH`, with the debug tools after it.
  ///
  /// The default, because a session entered to debug a failure that
  /// cannot run `gdb` by name has made the operator do the one piece of
  /// work it exists to save them. The build's own copies still win,
  /// which is what makes the default safe: see [`ShellPath`].
  #[default]
  Augmented,
}

impl PathMode {
  /// Every mode, in the order they are documented.
  pub const ALL: [Self; 2] = [Self::Build, Self::Augmented];

  /// The value as it is written in configuration.
  #[must_use]
  pub const fn key(self) -> &'static str {
    match self {
      Self::Build => "build",
      Self::Augmented => "augmented",
    }
  }

  /// The mode `key` names.
  ///
  /// # Errors
  ///
  /// [`UnknownPathMode`] when no mode has that name, carrying the
  /// offending spelling and the ones that would have worked. A mode
  /// nobody declared is an error rather than a silent fallback to the
  /// default, for the same reason an unknown configuration key is.
  pub fn of_key(key: &str) -> Result<Self, UnknownPathMode> {
    Self::ALL
      .into_iter()
      .find(|mode| mode.key() == key)
      .ok_or_else(|| {
        UnknownPathMode {
          offending: key.to_owned(),
        }
      })
  }
}

impl core::fmt::Display for PathMode {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(self.key())
  }
}

/// A path mode spelling no mode answers to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnknownPathMode {
  /// What was written.
  pub offending: String,
}

impl core::fmt::Display for UnknownPathMode {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(
      f,
      "unknown path mode `{}`, expected one of: ",
      self.offending
    )?;
    for (at, mode) in PathMode::ALL.iter().enumerate() {
      if at > 0 {
        f.write_str(", ")?;
      }
      write!(f, "{}", mode.key())?;
    }
    Ok(())
  }
}

impl core::error::Error for UnknownPathMode {}

/// One thing the session put into the environment.
///
/// # What is not a variant
///
/// Anything that would reach the derivation. There is no `Derivation`
/// case, no build input, no `NIX_` setting that a builder reads: the
/// variants are a tool directory and a dev shell, and both of them are
/// facts about the shell the operator is standing in.
///
/// ```compile_fail
/// use xi_debug::Injection;
/// use xi_view::PathRef;
/// // Injection is shell-only: there is no variant that reaches the
/// // derivation, so there is nothing that could change its hash.
/// let _ = Injection::Derivation {
///   drv: PathRef::store("/nix/store/aaa-hello.drv"),
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Injection {
  /// A debug tool, and the directory it is in.
  Tool {
    /// What the operator would type to run it.
    name: String,
    /// The directory holding it.
    from: PathRef,
  },
  /// A dev shell merged into the session's environment.
  DevShell {
    /// The installable it was taken from, as the operator wrote it.
    installable: String,
    /// The directory it contributes to the path.
    from:        PathRef,
  },
}

impl Injection {
  /// A debug tool in `from`.
  #[must_use]
  pub fn tool(name: impl Into<String>, from: PathRef) -> Self {
    Self::Tool {
      name: name.into(),
      from,
    }
  }

  /// A dev shell merged from `installable`.
  #[must_use]
  pub fn dev_shell(installable: impl Into<String>, from: PathRef) -> Self {
    Self::DevShell {
      installable: installable.into(),
      from,
    }
  }

  /// What kind of injection this is.
  #[must_use]
  pub const fn kind(&self) -> &'static str {
    match self {
      Self::Tool { .. } => "tool",
      Self::DevShell { .. } => "dev shell",
    }
  }

  /// What it is called.
  #[must_use]
  pub fn name(&self) -> &str {
    match self {
      Self::Tool { name, .. } => name,
      Self::DevShell { installable, .. } => installable,
    }
  }

  /// The directory it contributes to the path.
  #[must_use]
  pub const fn from(&self) -> &PathRef {
    match self {
      Self::Tool { from, .. } | Self::DevShell { from, .. } => from,
    }
  }

  /// How the listing labels it: that it was injected, then the kind,
  /// then the name.
  ///
  /// All three in one label rather than in three columns because the
  /// listing has to stay a flat set of rows that nothing caps, and a
  /// grouped rendering is the thing that caps. One spelling, here, so
  /// a second surface cannot label the same injection differently.
  #[must_use]
  pub fn label(&self) -> String {
    format!("injected {} {}", self.kind(), self.name())
  }
}

/// Everything the session injected, in the order it injected it.
///
/// A plain sequence with no cap and no [`Listing`](xi_view::Listing):
/// see this module's own documentation for why this is the one list
/// here that is never shortened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Injections {
  entries: Vec<Injection>,
}

impl Injections {
  /// Nothing injected.
  #[must_use]
  pub const fn new() -> Self {
    Self {
      entries: Vec::new(),
    }
  }

  /// Add an injection.
  #[must_use]
  pub fn with(mut self, injection: Injection) -> Self {
    self.entries.push(injection);
    self
  }

  /// Every injection, all of them, in order.
  #[must_use]
  pub fn entries(&self) -> &[Injection] {
    &self.entries
  }

  /// Whether the session injected nothing.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.entries.is_empty()
  }

  /// How many there are.
  #[must_use]
  pub const fn len(&self) -> usize {
    self.entries.len()
  }

  /// The `PATH` the session stands in.
  ///
  /// # Why the derivation is not a parameter
  ///
  /// > **THEN** they enter the shell only, never the derivation, so the
  /// > derivation's output hash is unchanged
  ///
  /// This is the whole of that, and it is an argument about the
  /// signature rather than about the body. Injection is a function from
  /// (the build's path, the injections) to a path. The derivation is
  /// not an input, so there is nothing a body could reach to change,
  /// and no amount of editing this function can make it change one. A
  /// `Vec<PathRef>` of path entries is also not a derivation: it has no
  /// inputs, no outputs and no hash.
  #[must_use]
  pub fn path(&self, mode: PathMode, build: Vec<PathRef>) -> ShellPath {
    ShellPath::assemble(mode, build, &self.entries)
  }
}

/// A `PATH`, as the session assembled it.
///
/// # Append, never prepend
///
/// > **THEN** debug tools are appended, so a tool the build itself
/// > relies on is never shadowed by a debug copy
///
/// [`Self::assemble`] is the only constructor, and it writes the
/// build's own entries first and the injected ones after, always. There
/// is no `prepend`, no `insert`, no index and no settable order; the
/// split between the two halves is a count the constructor computes,
/// which is what [`Self::builds_own`] and [`Self::injected`] are reads
/// of.
///
/// ```compile_fail
/// use xi_debug::{Injections, PathMode};
/// use xi_view::PathRef;
/// let mut path = Injections::new().path(PathMode::Augmented, Vec::new());
/// // The entries are private: nothing can be put in front of the
/// // build's own copy of a tool.
/// path.entries.insert(0, PathRef::store("/nix/store/aaa-gdb/bin"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellPath {
  mode:     PathMode,
  entries:  Vec<PathRef>,
  injected: usize,
}

impl ShellPath {
  /// The build's entries, then the injected ones.
  fn assemble(
    mode: PathMode,
    build: Vec<PathRef>,
    injections: &[Injection],
  ) -> Self {
    let mut entries = build;
    let injected = match mode {
      // The build's own path, exactly. The tools are still injected
      // and still listed; what they are not is on the path, which is
      // the whole difference between the two modes.
      PathMode::Build => 0,
      PathMode::Augmented => {
        let before = entries.len();
        for injection in injections {
          entries.push(injection.from().clone());
        }
        entries.len().saturating_sub(before)
      },
    };
    Self {
      mode,
      entries,
      injected,
    }
  }

  /// Which mode assembled it.
  #[must_use]
  pub const fn mode(&self) -> PathMode {
    self.mode
  }

  /// Every entry, in resolution order.
  #[must_use]
  pub fn entries(&self) -> &[PathRef] {
    &self.entries
  }

  /// The build's own entries, which always come first.
  #[must_use]
  pub fn builds_own(&self) -> &[PathRef] {
    let own = self.entries.len().saturating_sub(self.injected);
    self.entries.get(..own).unwrap_or_default()
  }

  /// The injected entries, which always come last.
  #[must_use]
  pub fn injected(&self) -> &[PathRef] {
    let own = self.entries.len().saturating_sub(self.injected);
    self.entries.get(own..).unwrap_or_default()
  }

  /// The path as a shell reads it.
  #[must_use]
  pub fn spelled(&self) -> String {
    self
      .entries
      .iter()
      .map(PathRef::spelled)
      .collect::<Vec<_>>()
      .join(":")
  }
}
