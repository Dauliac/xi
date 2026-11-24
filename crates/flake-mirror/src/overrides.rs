//! The `flake/` rewrite, typed.
//!
//! # What it is a port OF
//!
//! `crates/xi-flake/src/lib.rs` holds `transform_override_inputs`, and
//! this is the behaviour it has today, read rather than assumed:
//!
//! ```text
//! let mut result = args.to_vec();
//! let mut i = 0;
//! while i < result.len() {
//!   if result[i] == "--override-input" {
//!     if let Some(name) = result.get_mut(i + 1) {
//!       *name = format!("flake/{name}");
//!     }
//!     i += 3;
//!   } else {
//!     i += 1;
//!   }
//! }
//! ```
//!
//! The reason the rewrite exists is that the user names an input of THEIR
//! flake and the build is aimed at the mirror, whose only input is
//! `flake`. `--override-input nixpkgs …` would name an input the mirror
//! does not have; `--override-input flake/nixpkgs …` reaches through.
//!
//! # Three divergences, each deliberate
//!
//! 1. **The `=` spelling is recognised here and is not there.**
//!    `--override-input=nixpkgs <url>` passes today's string comparison
//!    untouched, so it reaches nix naming an input of the MIRROR, and nix
//!    refuses with "input 'nixpkgs' does not exist". There is no behaviour
//!    worth preserving in that, so it is not preserved.
//!
//! 2. **Prefixing cannot happen twice.** Today's function is a rewrite in place
//!    over argv, so applying it to its own output yields `flake/flake/nixpkgs`.
//!    Here the prefix is applied once, where argv is built, to a value that
//!    never carries it.
//!
//! 3. **It only ever saw one of the two argv channels.**
//!    `build_all_for_flake_ref` applies it to `extra_args` and not to
//!    `passthrough_args`. That is correct today, because
//!    `passthrough.to_nix_args()` is xi's own typed flag set and carries no
//!    `--override-input` - but it is correct by coincidence rather than by
//!    construction, and [`split_argv`] is deliberately a function over
//!    whichever slice the caller hands it rather than a rewrite of a channel.
//!
//! A truncated `--override-input` with no value behind it is NOT a
//! divergence: today it survives into the output unrewritten (the
//! `get_mut` returns `None` and the index walks off the end), and here it
//! lands in the residue, which is the same thing - nix sees it and
//! refuses with its own message about a missing argument.

/// The flag, as nix spells it.
pub const FLAG: &str = "--override-input";

/// The namespace every overridden input of the wrapped flake sits under
/// as seen from the mirror.
///
/// The mirror declares exactly one input, named `flake`, so this is that
/// name plus a separator and the two cannot drift: see
/// [`crate::invocation::INPUT`].
pub const PREFIX: &str = "flake/";

/// One `--override-input` aimed at the flake under test.
///
/// Holds the input name the CALLER wrote. The `flake/` namespace is added
/// when argv is built, which is what makes double-prefixing
/// unrepresentable rather than merely unlikely.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Override {
  input: String,
  value: String,
}

impl Override {
  /// An override of `input` to `value`, as the caller named them.
  pub fn new(input: impl Into<String>, value: impl Into<String>) -> Self {
    Self {
      input: input.into(),
      value: value.into(),
    }
  }

  /// The input name the caller wrote.
  #[must_use]
  pub fn input(&self) -> &str {
    &self.input
  }

  /// The value the caller wrote. Never rewritten: only the name is
  /// namespaced, and a flake reference means the same thing from either
  /// side of the mirror.
  #[must_use]
  pub fn value(&self) -> &str {
    &self.value
  }

  /// The input name as the mirror must spell it.
  #[must_use]
  pub fn mirrored_input(&self) -> String {
    format!("{PREFIX}{}", self.input)
  }

  /// The three argv words this override contributes.
  #[must_use]
  pub fn to_args(&self) -> [String; 3] {
    [FLAG.to_owned(), self.mirrored_input(), self.value.clone()]
  }
}

/// Split a flat argv into the overrides it carries and everything else,
/// preserving the order of both.
///
/// This is the boundary function: `xi-flake` holds user arguments as
/// `extra_args: &[String]` and has no typed view of them, so something
/// has to read the flag out of a word list. Doing it here rather than at
/// the call site is point 2 of the deletion test in `design.md` - delete
/// `flake-mirror` and the `flake/` rewrite reappears, scattered.
#[must_use]
pub fn split_argv(args: &[String]) -> (Vec<Override>, Vec<String>) {
  let equals = format!("{FLAG}=");
  let mut overrides = Vec::new();
  let mut residue = Vec::new();
  let mut at = 0;

  while at < args.len() {
    let Some(arg) = args.get(at) else { break };

    if arg.as_str() == FLAG
      && let (Some(input), Some(value)) = (args.get(at + 1), args.get(at + 2))
    {
      overrides.push(Override::new(input.clone(), value.clone()));
      at += 3;
      continue;
    }

    if let Some(input) = arg.strip_prefix(equals.as_str())
      && let Some(value) = args.get(at + 1)
    {
      overrides.push(Override::new(input, value.clone()));
      at += 2;
      continue;
    }

    residue.push(arg.clone());
    at += 1;
  }

  (overrides, residue)
}
