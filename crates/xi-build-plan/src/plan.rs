//! The request, the plan it resolves to, and the argv that plan is.
//!
//! # Three shapes, and why not one
//!
//! Task 2.13 names them: `Installables` stays "for explicit user
//! queries like `xi build .#a .#b`, where N is small and the user named
//! exactly those, so N evaluations is the honest cost of the request",
//! `Aggregate` is the one submission shape whose evaluation cost is flat
//! in the number of outputs, and `FlakeCheck` is `nix flake check`.
//!
//! MEASURED while implementing: none of the three names an existing
//! type. Nothing in this workspace declares `Plan`, `Installables` or
//! `FlakeCheck`, so task 2.13's "add `Plan::Aggregate` as a third
//! variant **beside** `Installables` and `FlakeCheck`" describes two
//! siblings that do not exist yet. This module creates all three.
//!
//! # Which flags go where is measured, not assumed
//!
//! Checked against nix 2.34.7's own `--help` and exit codes rather than
//! inferred from the flag names:
//!
//! | flag | `nix build` | `nix flake check` |
//! | --- | --- | --- |
//! | `--keep-going` | accepted (a config option, so not in `--help`) | accepted |
//! | `--log-format` | yes | yes |
//! | `--no-link` | yes | **no** |
//! | `--dry-run` | yes | **no**, it is `--no-build` |
//!
//! So [`Flags`] cannot render one list for both subcommands, and the
//! difference lives in [`Plan::argv`] where it can be read beside the
//! subcommand it belongs to.

use crate::tree::{Buildable, Systems, Tree, Unenumerated};

/// The aggregate's argv fragment, as `flake-mirror` produced it.
///
/// Opaque on purpose. Task 5.2 puts "the argv contract (the attribute is
/// `#default`, the input is named `flake`)" and the `flake/` override
/// rewrite inside `flake-mirror`, and task 5.4 forbids an edge to it.
/// Rebuilding the contract here would make two declarations of one fact;
/// splicing an opaque fragment makes none.
///
/// The composition root is the only place that holds both crates, which
/// is where `design.md` says the hand-off belongs: "the planner never
/// learns how a mirror is materialised and the mirror never learns how a
/// plan was chosen".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate(Vec<String>);

impl Aggregate {
  /// Wrap the fragment a mirror produced.
  #[must_use]
  pub const fn new(fragment: Vec<String>) -> Self {
    Self(fragment)
  }

  /// The fragment, for splicing into argv.
  #[must_use]
  pub fn fragment(&self) -> &[String] {
    &self.0
  }
}

/// One `--override-input`, before any crate has rewritten it.
///
/// The `flake/` prefix the aggregate needs is `flake-mirror`'s, so an
/// override that reaches [`Plan::Aggregate`] has already been rewritten
/// and spliced into the [`Aggregate`] fragment. That is why overrides
/// hang off the two [`Shape`] variants that still own theirs rather than
/// off [`Flags`]: a field every variant carried and one variant ignored
/// would read as a bug every time someone checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputOverride {
  /// The input's name in the flake being overridden.
  pub input:     String,
  /// What to point it at.
  pub flake_ref: String,
}

impl InputOverride {
  /// The three argv words this is.
  #[must_use]
  pub fn argv(&self) -> [&str; 3] {
    ["--override-input", &self.input, &self.flake_ref]
  }
}

/// The flags task 2.4 names, plus whatever the operator passed through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flags {
  /// `--keep-going`. Task 2.4 and `[BB-005]`: "one failure does not
  /// abort the remaining work".
  pub keep_going: bool,
  /// `--no-link`, on `nix build` only. A result symlink for an
  /// aggregate is a link to the aggregate, which is not a thing anyone
  /// asked to be pointed at.
  pub no_link:    bool,
  /// `--log-format <value>`. `[BB-005]` requires outcomes to be read
  /// from the structured stream rather than from rendered output, so
  /// the value task 2.4 names is `internal-json`.
  pub log_format: Option<String>,
  /// `--dry-run` on `nix build`, `--no-build` on `nix flake check`.
  pub dry:        bool,
  /// Everything after `--`, verbatim and last, so an operator can
  /// always override what was decided above.
  pub extra:      Vec<String>,
}

impl Flags {
  /// The three flags task 2.4 requires of a realisation submission.
  #[must_use]
  pub fn submission() -> Self {
    Self {
      keep_going: true,
      no_link:    true,
      log_format: Some("internal-json".to_owned()),
      dry:        false,
      extra:      Vec::new(),
    }
  }
}

/// What was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
  /// `xi build .#a .#b`. The attributes are FULL paths
  /// (`packages.x86_64-linux.hello`), not the bare names a user types:
  /// resolving `.#hello` to its per-system path is
  /// `xi_core::installable`'s job and happens before a request is built.
  Explicit {
    /// The attribute paths, relative to the flake reference.
    attributes: Vec<String>,
    /// Overrides to pass to `nix build`.
    overrides:  Vec<InputOverride>,
  },
  /// `xi build --all`, and the `xi ci` build stage. Routed through the
  /// aggregate per task 2.13.
  Everything {
    /// The fragment `flake-mirror` produced for this target.
    aggregate: Aggregate,
  },
  /// `xi check` with no target.
  Check {
    /// Overrides to pass to `nix flake check`.
    overrides: Vec<InputOverride>,
  },
}

/// A build request: what, for which systems, with which flags.
///
/// Defined here rather than reused. See this crate's docs: the only
/// existing "request" is `xi_flake::args::BuildArgs`, a clap parser in
/// an `xi-*` crate, and naming it is forbidden twice over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
  /// The flake whose outputs are at issue.
  pub flake_ref: String,
  /// Which systems' per-system outputs count.
  pub systems:   Systems,
  /// What was asked for.
  pub shape:     Shape,
  /// Flags every submission carries.
  pub flags:     Flags,
}

/// One submission to Nix, and everything a reporter needs about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
  /// One `nix build` carrying every named installable.
  Installables {
    /// `<flake_ref>#<attribute>`, in the order the request named them.
    installables: Vec<String>,
    /// Overrides, verbatim.
    overrides:    Vec<InputOverride>,
    /// What the tree says each named attribute is. A named attribute
    /// absent from here is in `unknown`.
    selected:     Vec<Buildable>,
    /// Attributes the request named that the tree does not show as
    /// realisable. NOT an error: the tree is one evaluation's view and
    /// `legacyPackages` alone is enough to make it incomplete (Nix
    /// refuses to descend). A caller may warn; it must not refuse.
    unknown:      Vec<String>,
    /// Flags, rendered by [`Plan::argv`] for `nix build`.
    flags:        Flags,
  },
  /// `nix flake check`.
  FlakeCheck {
    /// The flake to check.
    flake_ref: String,
    /// Overrides, verbatim.
    overrides: Vec<InputOverride>,
    /// Flags, rendered by [`Plan::argv`] for `nix flake check`.
    flags:     Flags,
  },
  /// One `nix build` of the aggregate, which depends on every output of
  /// the target. Evaluation cost is flat in the number of outputs,
  /// which is the whole reason this variant exists
  /// (`measurement-eval-sharing-and-the-aggregate.md`).
  Aggregate {
    /// The fragment `flake-mirror` produced. Spliced, never composed.
    aggregate:    Aggregate,
    /// The flake the aggregate covers. RECORDED, not spliced: the
    /// fragment already names it, and a second `--override-input flake`
    /// would be a second declaration of the same fact.
    target:       String,
    /// What the tree says the aggregate will realise. The argv does not
    /// carry this - the aggregate enumerates inside Nix, which is what
    /// makes it one evaluation - but `[BB-005]` cannot report "the
    /// others succeeded" without knowing who the others were.
    expected:     Vec<Buildable>,
    /// Subtrees Nix declined to walk, so `expected` can be read as the
    /// incomplete list it is rather than as a census.
    unenumerated: Vec<Unenumerated>,
    /// Flags, rendered by [`Plan::argv`] for `nix build`.
    flags:        Flags,
  },
}

/// Resolve a request against a flake output tree.
///
/// Total: there is no failure mode here that is not a malformed tree,
/// and a malformed tree cannot be read as a [`Tree`] in the first place.
/// An attribute the request names and the tree does not know becomes
/// `unknown` rather than an error, for the reason recorded on that
/// field.
#[must_use]
pub fn plan(request: &Request, tree: &Tree<'_>) -> Plan {
  match request.shape {
    Shape::Check { ref overrides } => {
      Plan::FlakeCheck {
        flake_ref: request.flake_ref.clone(),
        overrides: overrides.clone(),
        flags:     request.flags.clone(),
      }
    },
    Shape::Everything { ref aggregate } => {
      Plan::Aggregate {
        aggregate:    aggregate.clone(),
        target:       request.flake_ref.clone(),
        expected:     tree.buildable(&request.systems),
        unenumerated: tree.unenumerated(&request.systems),
        flags:        request.flags.clone(),
      }
    },
    Shape::Explicit {
      ref attributes,
      ref overrides,
    } => {
      let known = tree.buildable(&request.systems);

      let selected: Vec<Buildable> = known
        .iter()
        .filter(|found| attributes.contains(&found.attribute))
        .cloned()
        .collect();

      let unknown: Vec<String> = attributes
        .iter()
        .filter(|wanted| !known.iter().any(|found| &&found.attribute == wanted))
        .cloned()
        .collect();

      Plan::Installables {
        installables: attributes
          .iter()
          .map(|attribute| format!("{}#{attribute}", request.flake_ref))
          .collect(),
        overrides: overrides.clone(),
        selected,
        unknown,
        flags: request.flags.clone(),
      }
    },
  }
}

impl Plan {
  /// The argv this plan is, starting at the subcommand.
  ///
  /// `argv[0]` is deliberately absent: choosing the `nix` binary is
  /// `XI_NIX_BIN` and a `PATH` lookup, which is IO and belongs to
  /// `nix-command`. So the first word here is `build`, or `flake`
  /// followed by `check`.
  #[must_use]
  pub fn argv(&self) -> Vec<String> {
    match *self {
      Self::Installables {
        ref installables,
        ref overrides,
        ref flags,
        ..
      } => {
        let mut argv = vec!["build".to_owned()];
        argv.extend(installables.iter().cloned());
        push_overrides(&mut argv, overrides);
        push_build_flags(&mut argv, flags);
        argv
      },
      Self::Aggregate {
        ref aggregate,
        ref flags,
        ..
      } => {
        let mut argv = vec!["build".to_owned()];
        argv.extend(aggregate.fragment().iter().cloned());
        push_build_flags(&mut argv, flags);
        argv
      },
      Self::FlakeCheck {
        ref flake_ref,
        ref overrides,
        ref flags,
      } => {
        let mut argv =
          vec!["flake".to_owned(), "check".to_owned(), flake_ref.clone()];
        push_overrides(&mut argv, overrides);
        push_check_flags(&mut argv, flags);
        argv
      },
    }
  }

  /// The flags this plan will submit with.
  #[must_use]
  pub const fn flags(&self) -> &Flags {
    match *self {
      Self::Installables { ref flags, .. }
      | Self::Aggregate { ref flags, .. }
      | Self::FlakeCheck { ref flags, .. } => flags,
    }
  }
}

fn push_overrides(argv: &mut Vec<String>, overrides: &[InputOverride]) {
  for over in overrides {
    argv.extend(over.argv().into_iter().map(str::to_owned));
  }
}

/// `nix build`'s four.
fn push_build_flags(argv: &mut Vec<String>, flags: &Flags) {
  if flags.keep_going {
    argv.push("--keep-going".to_owned());
  }
  if flags.no_link {
    argv.push("--no-link".to_owned());
  }
  if let Some(ref format) = flags.log_format {
    argv.push("--log-format".to_owned());
    argv.push(format.clone());
  }
  if flags.dry {
    argv.push("--dry-run".to_owned());
  }
  argv.extend(flags.extra.iter().cloned());
}

/// `nix flake check`'s two, plus the one that is spelled differently.
///
/// MEASURED on nix 2.34.7: `--no-link` is not a `nix flake check` flag
/// and `--dry-run` is spelled `--no-build` there. Emitting either as
/// `nix build` spells it turns a plan into an unrecognised-flag error.
fn push_check_flags(argv: &mut Vec<String>, flags: &Flags) {
  if flags.keep_going {
    argv.push("--keep-going".to_owned());
  }
  if let Some(ref format) = flags.log_format {
    argv.push("--log-format".to_owned());
    argv.push(format.clone());
  }
  if flags.dry {
    argv.push("--no-build".to_owned());
  }
  argv.extend(flags.extra.iter().cloned());
}
