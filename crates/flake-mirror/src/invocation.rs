//! The argv contract.
//!
//! Three facts, and they are the whole of it:
//!
//! - the attribute is `default`, reached as `<mirror>#default`
//! - the wrapped flake arrives as `--override-input flake <target>`
//! - every override the caller asked for arrives namespaced under that same
//!   input name
//!
//! Read off `build_all_for_flake_ref` in `crates/xi-flake/src/lib.rs`,
//! which spells them against a GitHub reference and a pinned revision:
//!
//! ```text
//! let devour_installable =
//!   format!("github:srid/devour-flake/{DEVOUR_FLAKE_REV}#default");
//! …
//!   .arg(&devour_installable)
//!   .arg("--override-input")
//!   .arg("flake")
//!   .arg(flake_ref)
//!   .arg("--no-link")
//!   .args(passthrough_args)
//!   .args(&extra_args);
//! ```
//!
//! # What this deliberately does NOT emit
//!
//! `--no-link`, `--dry-run`, `--keep-going`, `--log-format`, and whether
//! build logs are printed. Those are submission policy: they say what the
//! caller wants done with the result, not how the mirror is aimed, and
//! `xi-build-plan` plus the composition root own them. Three of the five
//! are already decided elsewhere in `xi-flake` today (`dry` becomes
//! `--dry-run` at its own call site, `print_build_logs(false)` is set on
//! the command builder).
//!
//! The one at risk of being dropped on the way through is `--no-link`,
//! because today it sits in the same statement as the override. An
//! `xi ci` that stops passing it starts dropping a `result` symlink in
//! the user's working directory. Whoever wires this crate into `xi-flake`
//! has to keep emitting it; it is not here.

use crate::Override;

/// The attribute the mirror exposes, and the only one.
///
/// A bare `#default` resolves through `packages.<currentSystem>`, which
/// is why `mirror.nix` builds `packages.<system>.default` rather than a
/// top-level attribute.
pub const ATTRIBUTE: &str = "default";

/// The name of the mirror's one input: the flake under test.
pub const INPUT: &str = "flake";

/// The argv words that aim one `nix build` at one flake through the
/// mirror.
///
/// A value rather than a `Vec<String>` so that "these words are the
/// mirror's" stays visible after the caller appends its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
  args: Vec<String>,
}

impl Invocation {
  /// Aim the mirror rooted at `mirror_ref` at `target`.
  pub(crate) fn new(
    mirror_ref: &str,
    target: &str,
    overrides: &[Override],
  ) -> Self {
    let mut args = vec![
      format!("{mirror_ref}#{ATTRIBUTE}"),
      crate::overrides::FLAG.to_owned(),
      INPUT.to_owned(),
      target.to_owned(),
    ];

    for over in overrides {
      args.extend(over.to_args());
    }

    Self { args }
  }

  /// The words, in order.
  #[must_use]
  pub fn args(&self) -> &[String] {
    &self.args
  }

  /// The words, owned.
  #[must_use]
  pub fn into_args(self) -> Vec<String> {
    self.args
  }

  /// The installable: the first word, and the only one that is not a
  /// flag or a flag's value.
  #[must_use]
  pub fn installable(&self) -> &str {
    self.args.first().map_or("", String::as_str)
  }
}
