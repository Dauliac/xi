//! Which flake outputs to submit to Nix, and the argv that submits them.
//!
//! # The one decision this crate owns
//!
//! Three submission shapes, and the split is forced by Nix rather than
//! chosen:
//!
//! * [`Plan::Installables`] - the caller named exactly these attributes.
//! * [`Plan::Aggregate`] - the whole flake, reached through one derivation that
//!   depends on every output. MEASURED: ten installables in one `nix build`
//!   evaluate the flake's shared ancestry ten times, where the aggregate
//!   evaluates it once (233ms, 1255ms and 240ms respectively on Lix 2.95.2).
//!   That is why the aggregate exists and why it is permanent.
//! * [`Plan::FlakeCheck`] - `nix flake check` takes no installables at all and
//!   does strictly more than realise `checks.*`, so it cannot be folded into
//!   the installable list without changing what `xi check` means.
//!
//! # What it deliberately does not own
//!
//! No IO. A tree goes in, an [`Invocation`] comes out.
//!
//! And it does not finish [`Plan::Aggregate`]'s argv. The mirror reference
//! and the `flake/` override rewrite belong to `flake-mirror`, which is a
//! sibling crate this one must not name. [`Invocation::NeedsMirror`] is how
//! that hand-off is made explicit instead of being a `None` a caller can
//! forget to handle.

#![forbid(unsafe_code)]

use serde_json::Value;

/// Flags every build submission carries, in the order a reader expects.
///
/// `--keep-going` is not optional: a single invocation only gives the same
/// reporting granularity as one-process-per-derivation if the other
/// derivations keep building after the first failure.
///
/// `--log-format internal-json` is what makes the outcome per-derivation
/// rather than a wall of text. Nothing live can be built on rendered output.
const BUILD_FLAGS: [&str; 4] =
  ["--no-link", "--keep-going", "--log-format", "internal-json"];

/// What to submit to Nix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
  /// Build exactly these installables.
  Installables(Vec<String>),
  /// Build every output of this flake, through the mirror.
  Aggregate {
    /// The flake the mirror is aimed at.
    flake_ref: String,
  },
  /// Run `nix flake check` on this flake.
  FlakeCheck {
    /// The flake to check.
    flake_ref: String,
  },
}

/// The argv for a [`Plan`], or the hand-off when this crate cannot finish it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
  /// A complete argv, ready to run.
  Ready(Vec<String>),
  /// `flake-mirror` finishes this one: it owns the mirror reference and the
  /// `flake/` override rewrite, and this crate may not name it.
  NeedsMirror {
    /// The flake to aim the mirror at.
    flake_ref:   String,
    /// Passthrough the mirror must forward, after rewriting any
    /// `--override-input` to target the mirror's `flake` input.
    passthrough: Vec<String>,
  },
}

impl Plan {
  /// The argv for this plan.
  ///
  /// `passthrough` is appended verbatim for the two shapes this crate can
  /// finish, and handed on untouched for the one it cannot.
  #[must_use]
  pub fn invocation(&self, passthrough: &[String]) -> Invocation {
    match self {
      Self::Installables(attrs) => {
        let mut argv = vec!["build".to_owned()];
        argv.extend(attrs.iter().cloned());
        argv.extend(BUILD_FLAGS.iter().map(|f| (*f).to_owned()));
        argv.extend(passthrough.iter().cloned());
        Invocation::Ready(argv)
      },
      Self::FlakeCheck { flake_ref } => {
        // `nix flake check` takes a flake ref, never an installable, and
        // accepts only `--all-systems` and `--no-build` of its own.
        let mut argv = vec![
          "flake".to_owned(),
          "check".to_owned(),
          flake_ref.clone(),
          "--log-format".to_owned(),
          "internal-json".to_owned(),
        ];
        argv.extend(passthrough.iter().cloned());
        Invocation::Ready(argv)
      },
      Self::Aggregate { flake_ref } => {
        Invocation::NeedsMirror {
          flake_ref:   flake_ref.clone(),
          passthrough: passthrough.to_vec(),
        }
      },
    }
  }
}

/// Every buildable attribute path in `show`, for one system.
///
/// `show` is a `nix flake show --json` tree. `categories` is the set of
/// top-level output categories whose leaves are derivations; the caller
/// supplies it rather than this crate re-deriving it, because the workspace
/// already holds one source of truth for that taxonomy and a second one here
/// would be free to disagree with it.
///
/// Leaves are taken only where the tree says `"type": "derivation"`, so an
/// app or a template under the same category is skipped rather than
/// submitted and failed later.
#[must_use]
pub fn buildable_installables(
  show: &Value,
  flake_ref: &str,
  system: &str,
  categories: &[&str],
) -> Vec<String> {
  let mut out = Vec::new();
  for category in categories {
    let Some(by_system) = show.get(*category) else {
      continue;
    };
    // A category is either per-system (`packages.<system>.<name>`) or flat
    // (`nixosConfigurations.<name>`). Try the system key first and fall
    // back, rather than carrying a second list of which is which.
    let leaves = by_system.get(system).unwrap_or(by_system);
    let Some(entries) = leaves.as_object() else {
      continue;
    };
    for (name, leaf) in entries {
      if leaf.get("type").and_then(Value::as_str) == Some("derivation") {
        if by_system.get(system).is_some() {
          out.push(format!("{flake_ref}#{category}.{system}.{name}"));
        } else {
          out.push(format!("{flake_ref}#{category}.{name}"));
        }
      }
    }
  }
  out.sort();
  out.dedup();
  out
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A `nix flake show --json` tree, trimmed to the shapes that matter: a
  /// per-system category with a non-derivation sibling, a flat category,
  /// and a category the caller did not ask for.
  fn show() -> Value {
    serde_json::json!({
      "packages": {
        "x86_64-linux": {
          "b":   { "type": "derivation", "name": "b" },
          "a":   { "type": "derivation", "name": "a" },
          "app": { "type": "app" }
        }
      },
      "checks": {
        "x86_64-linux": {
          "c": { "type": "derivation", "name": "c" }
        }
      },
      "templates": {
        "t": { "type": "template" }
      }
    })
  }

  #[test]
  fn buildable_takes_derivations_and_skips_everything_else() {
    let got = buildable_installables(&show(), ".", "x86_64-linux", &[
      "packages",
      "checks",
      "templates",
    ]);
    assert_eq!(got, vec![
      ".#checks.x86_64-linux.c".to_owned(),
      ".#packages.x86_64-linux.a".to_owned(),
      ".#packages.x86_64-linux.b".to_owned(),
    ]);
  }

  #[test]
  fn a_category_the_flake_does_not_declare_is_not_an_error() {
    let got =
      buildable_installables(&show(), ".", "x86_64-linux", &["devShells"]);
    assert!(got.is_empty());
  }

  #[test]
  fn installables_carry_the_flags_that_make_reporting_per_derivation() {
    let plan = Plan::Installables(vec![".#a".to_owned(), ".#b".to_owned()]);
    let Invocation::Ready(argv) = plan.invocation(&[]) else {
      panic!("installables are finishable here");
    };
    assert_eq!(argv[0], "build");
    assert!(argv.contains(&"--keep-going".to_owned()));
    assert!(argv.contains(&"internal-json".to_owned()));
  }

  #[test]
  fn flake_check_takes_a_ref_and_never_an_installable() {
    let plan = Plan::FlakeCheck {
      flake_ref: ".".to_owned(),
    };
    let Invocation::Ready(argv) = plan.invocation(&[]) else {
      panic!("flake check is finishable here");
    };
    assert_eq!(argv[..3], ["flake", "check", "."]);
    assert!(!argv.iter().any(|a| a.contains('#')));
  }

  #[test]
  fn the_aggregate_is_handed_to_the_mirror_rather_than_half_built() {
    let plan = Plan::Aggregate {
      flake_ref: "/tmp/f".to_owned(),
    };
    let passthrough = vec!["--override-input".to_owned(), "n".to_owned()];
    assert_eq!(plan.invocation(&passthrough), Invocation::NeedsMirror {
      flake_ref:   "/tmp/f".to_owned(),
      passthrough: passthrough.clone(),
    });
  }

  #[test]
  fn passthrough_reaches_every_shape_this_crate_finishes() {
    let extra = vec!["--max-jobs".to_owned(), "4".to_owned()];
    for plan in [
      Plan::Installables(vec![".#a".to_owned()]),
      Plan::FlakeCheck {
        flake_ref: ".".to_owned(),
      },
    ] {
      let Invocation::Ready(argv) = plan.invocation(&extra) else {
        panic!("both shapes are finishable");
      };
      assert!(argv.ends_with(&extra), "{argv:?}");
    }
  }
}
