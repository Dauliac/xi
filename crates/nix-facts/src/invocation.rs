//! How to ask, stated by a crate that may not ask.

/// The invocation that would answer a question, as data rather than as a
/// spawn.
///
/// # Why this type exists at all
///
/// This crate performs no IO
/// (`docs/adr/0001-three-crates-for-nix-state.md`), and
/// [`crate::Question`] has to say HOW TO ASK or the fact store has
/// nothing to run. Those two are only compatible if asking is split in
/// two: a question STATES an invocation, and the store RUNS it. This is
/// the stated half, and it is the whole reason a `get` that obtains can
/// exist without this crate growing a process.
///
/// Bead `xi-lyxl`. Before it, `Question` declared an answer type and two
/// constants and nothing that could produce an answer, so
/// `xi_fact_store::Facts::get` had one body and it was an error.
///
/// # What it deliberately does NOT carry
///
/// **The binary.** A question names no `nix`; the store supplies one
/// from [`crate::Env`]. That is not tidiness: the installation key mixed
/// into every composed key is the identity of the runtime in that `Env`
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 2), so a
/// question that could name its own binary could be answered by a
/// runtime the key does not describe. The key would then fail to move on
/// a Nix upgrade for exactly the questions that chose their own runtime,
/// which is the failure class this whole design exists to prevent.
///
/// **A subcommand slot.** The arguments are one flat list, because the
/// invocations this has to express are not all `nix <subcommand>`:
/// `--version` is a global flag with no subcommand at all, and the
/// three `OnceLock`s of bead `xi-watm.2.6` are two of those plus a
/// `nix config show`. A type that modelled a subcommand would have to
/// make it optional, which is a slot that says nothing.
///
/// **A timeout, a working directory, an stdin.** None of the four
/// recipes needs one, and each would be a policy this crate cannot hold
/// an opinion about. They belong to the runner if they are ever needed.
///
/// # Arguments are `String` and not `OsString`
///
/// A store path on Linux is allowed to be any byte sequence, so
/// `OsString` is the faithful spelling and this is the narrower one.
/// It is narrower for a measured reason rather than for convenience:
/// [`crate::StorePath::parse_in`] already REFUSES a path whose bytes are
/// not UTF-8, so the one family whose argument is a path cannot carry a
/// non-UTF-8 one as far as this type. A question that genuinely needed
/// one could not be keyed either, since a key is a `String`.
///
/// DECLARED, so the limit is visible where a reader meets it: if a
/// family ever needs a non-UTF-8 argument, this type and the key both
/// have to change, and the key is the harder half.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
  args: Vec<String>,
  env:  Vec<(String, String)>,
}

impl Invocation {
  /// Ask `nix` with `args`, which is the argv AFTER the binary.
  pub fn new<I, S>(args: I) -> Self
  where
    I: IntoIterator<Item = S>,
    S: Into<String>,
  {
    Self {
      args: args.into_iter().map(Into::into).collect(),
      env:  Vec::new(),
    }
  }

  /// Run it with `key` set to `value`.
  ///
  /// # Why an environment override belongs to the QUESTION
  ///
  /// `crates/xi-core/src/nix_trust.rs` sets `NIX_USER_CONF_FILES` to the
  /// empty string deliberately, to ask for the HOST's answer rather than
  /// the invoking user's self-report.
  /// `openspec/changes/xi-nix-fact-repository/design.md` section 2 names
  /// that as the subtlety a migration must not flatten: **that override
  /// is part of the question, not of the invocation's surroundings**, or
  /// the fact is keyed wrongly and trust detection breaks. So it is
  /// stated here, where the question states it, rather than in
  /// [`crate::Env`], which is shared by every question.
  ///
  /// # Set-only, measured rather than assumed
  ///
  /// There is no way to UNSET a variable. The one override in the tree
  /// is that `NIX_USER_CONF_FILES=""`, which is a SET to the empty
  /// string and not a removal, and the distinction matters to Nix: an
  /// unset variable means "use the default user config files" while an
  /// empty one means "use none". A removal would therefore be a
  /// different question, and nothing asks it yet.
  ///
  /// DECLARED BLIND SPOT, in the manner this crate's neighbours declare
  /// theirs. `key` and `value` are both `String`, so a caller that
  /// exchanges them compiles and asks a different question stably. That
  /// is the same hazard `Installation`'s two environment-variable
  /// newtypes close one crate's method at a time, and the same remedy
  /// would work here; it is not taken yet because there is one call site
  /// to protect and it does not exist until bead `xi-watm.2.7`.
  #[must_use]
  pub fn with_env(
    mut self,
    key: impl Into<String>,
    value: impl Into<String>,
  ) -> Self {
    self.env.push((key.into(), value.into()));
    self
  }

  /// The argv after the binary, in the order it was stated.
  #[must_use]
  pub fn args(&self) -> &[String] {
    &self.args
  }

  /// The environment overrides, in the order they were stated.
  ///
  /// Order is kept rather than sorted, because two settings of one
  /// variable are resolved by the last one in a process environment and
  /// sorting would silently choose a different winner.
  #[must_use]
  pub fn env(&self) -> &[(String, String)] {
    &self.env
  }
}
